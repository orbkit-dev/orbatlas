// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.75: text of names/ and annotations/ never becomes a command of the decompiler's console,
//! which reads one command a line. Over named.c's module and the pinned decomp, each place a type or
//! a name is written is given one with a line break and a harmless second line, `echo`: every
//! command stays one line, nothing of the second line is run, the function's C is shown, and a note
//! says what was not applied. The control of each is the same place well spelled, applied with no
//! note. ⚠ A missing decomp or LLVM is a failure, never a skip.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use atlas_choices::annotations::{self, Annotations};
use atlas_decomp::c::{c_of, given};
use atlas_decomp::decomp::{Decomp, Decompiler};
use atlas_decomp::ghidra_facts::{facts, Declarations, Declared, Library, Signature};
use atlas_decomp::listing::Naming;
use atlas_external::constants::{Families, Family};
use atlas_image::ghidra_image::{binary_image, destination};
use atlas_image::image::{self, Image};
use atlas_testkit::sce::{NAMED_EXPORTS, NAMED_IMPORTS};
use atlas_testkit::{nid, sha256};
use serde_json::{json, Map, Value};

/// The function read, and the second line no console may run.
const EXPORT: &str = "sceNamedFail";
const PLANTED: &str = "echo planted";

fn raw() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let module = atlas_testkit::sce::build_named(&dir).unwrap_or_else(|e| panic!("{e}"));
        std::fs::read(module).expect("named.oelf")
    })
}

/// The functions of names/ as their entries give them.
struct Entries;

impl Declarations for Entries {
    fn declaration(
        &self,
        library: &Library,
        nid_: &str,
        known: Option<&str>,
    ) -> Result<(Declared, bool), String> {
        let entries = library.names["functions"].as_array().expect("functions");
        let e = entries
            .iter()
            .find(|e| e["function"].as_str().is_some_and(|n| nid(n) == nid_))
            .ok_or_else(|| format!("{} has no names entry", known.unwrap_or(nid_)))?;
        let word = |v: &Value| v.as_str().expect("a string").to_string();
        let returns = word(&e["returns"]);
        let params: Vec<(String, Option<String>)> = e["params"]
            .as_array()
            .expect("params")
            .iter()
            .map(|p| (word(&p["type"]), Some(word(&p["name"]))))
            .collect();
        let list: Vec<String> = params
            .iter()
            .map(|(t, n)| format!("{t} {}", n.as_deref().unwrap_or("")))
            .collect();
        Ok((
            Declared {
                text: format!("{returns} {}({});", word(&e["function"]), list.join(", ")),
                signature: Some(Signature {
                    returns,
                    params: Some(params),
                    variadic: false,
                }),
            },
            false,
        ))
    }
}

struct NoFamily;

impl Families for NoFamily {
    fn family(&self, tree: &str, _: &str, _: &str) -> Result<Family, String> {
        Err(format!("no tree {tree}"))
    }
}

/// names/ and annotations/ of the module, everything well spelled: a prototype whose parameter is a
/// pointer to a structure of names/, a local and a global.
fn documents() -> Value {
    let image = Image::read(raw().clone()).expect("named's image");
    let at = image.export_address(&nid(EXPORT)).expect("exported");
    json!({
        "names": {
            "structures": [{"structure": "SceNamedParam", "size": 8, "fields": [
                {"offset": 0, "size": 4, "name": "first", "type": "int32_t"},
                {"offset": 4, "size": 4, "name": "second", "type": "uint32_t"},
            ]}],
            "functions": [{"function": EXPORT, "returns": "uint32_t",
                           "params": [{"name": "given", "type": "SceNamedParam *"}]}],
        },
        "annotations": {
            "functions": [{"address": format!("{at:#x}"), "name": "named_label"}],
            "locals": [{"function": format!("{at:#x}"), "register": "RBX",
                        "at": format!("{at:#x}"), "name": "kept", "type": "uint32_t"}],
            "structures": [{"id": "s", "name": "NamedState", "size": 8, "fields": [
                {"offset": 0, "size": 4, "name": "first", "type": "int32_t"},
                {"offset": 4, "size": 4, "name": "second", "type": "uint32_t"},
            ]}],
            "globals": [
                {"at": format!("{:#x}", state(&image)), "name": "g_state", "size": 4,
                 "type": "uint32_t"},
            ],
        },
    })
}

/// A data word no fact of the module covers: the last 4 bytes of its data segment's page.
fn state(image: &Image) -> u64 {
    binary_image(image, &Naming::default()).extern_base - 0x40
}

/// What a reading sent and showed.
struct Read {
    /// Every command decomp was sent.
    sent: Vec<String>,
    /// The C's lines, its comments too, and what is said of the reading.
    c: String,
    notes: String,
}

fn read(documents: &Value) -> Read {
    read_named(documents, EXPORT, json!({"functions": {}}))
}

/// [`read`], with the function under the name `called` and `measured` of the module.
fn read_named(documents: &Value, called: &str, measured: Value) -> Read {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let names: Map<String, Value> = documents["names"].as_object().expect("names").clone();
    let doc = documents["annotations"].as_object().expect("annotations");
    let a: Annotations = annotations::Annotations::of(doc);
    let image = Image::read(raw().clone()).expect("named's image");
    let naming = Naming {
        image: image::Naming {
            names: NAMED_EXPORTS
                .iter()
                .chain(NAMED_IMPORTS)
                .map(|n| (nid(n), if *n == EXPORT { called } else { n }.to_string()))
                .collect(),
            ..Default::default()
        },
        ..Default::default()
    };
    let written = binary_image(&image, &naming);
    let extern_base = written.extern_base;
    let lib = [Library {
        measured: &measured,
        names: &names,
    }];
    let f = facts(&image, &naming, &lib, &written, &Entries, &NoFamily);
    let g = given(Some(Ok(a)), None, &f);
    let trace = dir.join("trace.txt");
    let root = atlas_testkit::pins::ghidra().unwrap_or_else(|e| panic!("{e}"));
    let mut d = Decompiler::new(Decomp {
        trace: Some(trace.clone()),
        ..Decomp::at(&root)
    });
    let sha = sha256(raw());
    d.open_annotated(
        &sha,
        written,
        f.commands.clone(),
        BTreeSet::new(),
        g.decomp.clone(),
    );
    let at = image.export_address(&nid(EXPORT)).expect("exported");
    let decompiled = d.decompile(&sha, at).unwrap_or_else(|e| panic!("{e}"));
    let p = c_of(&decompiled, &f, &measured, &g, |to| {
        destination(&image, extern_base, to)
    });
    let sent = std::fs::read_to_string(&trace).expect("the trace");
    Read {
        sent: sent
            .lines()
            .filter(|l| !l.starts_with("#>"))
            .map(str::to_string)
            .collect(),
        c: p.lines.iter().map(|l| l.text() + "\n").collect(),
        notes: p
            .warnings
            .iter()
            .chain(&g.notes)
            .fold(String::new(), |all, n| all + n + "\n"),
    }
}

/// `documents` with the text at `pointer` followed by a line break and [`PLANTED`].
fn planted(pointer: &str) -> Read {
    let mut documents = documents();
    let text = documents.pointer_mut(pointer).expect(pointer);
    *text = json!(format!("{}\n{PLANTED}", text.as_str().expect("a string")));
    read(&documents)
}

/// The control of every place below: well spelled, each is applied and nothing is said of it.
#[test]
fn a_well_spelled_type_and_name_are_applied_with_no_note() {
    let r = read(&documents());
    let said = format!("{}\n{}", r.notes, r.c);
    assert!(!said.contains("not applied"), "{said}");
    for applied in ["SceNamedParam", "given"] {
        assert!(r.c.contains(applied), "{applied}: {}", r.c);
    }
    let all = r.sent.join("\n");
    for told in ["g_state", "SceNamedParam", EXPORT] {
        assert!(all.contains(told), "{told}: {all}");
    }
}

/// Each place: nothing planted is a command of its own, the C is shown, and its notes say what.
#[test]
fn a_line_break_in_a_type_or_a_name_is_no_command_and_the_c_is_shown() {
    for (pointer, said) in [
        ("/names/functions/0/params/0/type", "has no place in a type"),
        ("/names/functions/0/returns", "has no place in a type"),
        ("/names/functions/0/params/0/name", "not a C identifier"),
        ("/annotations/locals/0/type", "the type of kept"),
        ("/annotations/locals/0/name", "not a C identifier"),
        ("/annotations/globals/0/type", "the type of g_state"),
        ("/annotations/globals/0/name", "not a C identifier"),
        ("/annotations/functions/0/name", "not a C identifier"),
        ("/annotations/structures/0/name", "not a C identifier"),
    ] {
        let r = planted(pointer);
        let own = r.sent.iter().find(|c| c.trim_start().starts_with("echo"));
        assert_eq!(None, own, "{pointer}");
        assert!(
            r.c.contains(EXPORT) && r.c.contains("return"),
            "{pointer}: {}",
            r.c
        );
        // A comment of the C is wrapped: its words, on one line.
        let all = format!("{} {}", r.notes, r.c);
        let all = all.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            all.contains(said) && (all.contains("not applied: ") || all.contains("not sent: ")),
            "{pointer}: {all}"
        );
    }
}

/// A structure's field, and the structure's own name, in names/: the structure is not told, so what
/// points at it is not either, and the C is shown.
#[test]
fn a_line_break_in_a_structure_of_names_is_no_command_and_the_c_is_shown() {
    for pointer in [
        "/names/structures/0/fields/0/type",
        "/names/structures/0/fields/0/name",
        "/names/structures/0/structure",
    ] {
        let r = planted(pointer);
        let own = r.sent.iter().find(|c| c.trim_start().starts_with("echo"));
        assert_eq!(None, own, "{pointer}");
        assert!(
            r.c.contains(EXPORT) && r.c.contains("return"),
            "{pointer}: {}",
            r.c
        );
        // The control is the test above: there the structure is told with both its fields.
        assert!(
            !r.sent
                .iter()
                .any(|c| c.contains("struct SceNamedParam") && c.contains("first")),
            "{pointer}: {:#?}",
            r.sent
        );
    }
}

/// A comment is the rest of its command's line. What names/ calls the kind of a set is text of a
/// comment as it is written: with a control character it goes on one line, the comment still sent.
/// The control: quotes, semicolons and brackets go as they are, and end nothing.
#[test]
fn a_comment_goes_on_one_line() {
    let with = |kind: &str| {
        let mut documents = documents();
        documents["names"]["constants"] = json!([
            {"set": "SceNamedStatus", "kind": kind, "base": "int32_t",
             "values": [{"value": 1, "name": "SCE_NAMED_ONE",
                         "sources": [{"for": ["name"], "kind": "reading"}]}]},
        ]);
        documents["names"]["functions"][0]["returns"] = json!("SceNamedStatus");
        read(&documents)
    };
    for (kind, on_one_line) in [
        ("a  \"b\"; (c) # d", "a  \"b\"; (c) # d"),
        ("enum\necho planted", "enum echo planted"),
        ("enum\r\n\u{3}echo planted\u{1b}", "enum echo planted"),
    ] {
        let r = with(kind);
        let own = r.sent.iter().find(|c| c.trim_start().starts_with("echo"));
        assert_eq!(None, own, "{kind:?}");
        assert!(
            r.sent.iter().any(|c| c.starts_with("comment instruction ")
                && c.contains(&format!("the set SceNamedStatus ({on_one_line}"))),
            "{kind:?}: {:#?}",
            r.sent
        );
        assert!(r.c.contains("SceNamedStatus sceNamedFail"), "{}", r.c);
    }
}

/// The console's own prompt in a type costs no function its C, and no command holds it: an answer
/// is not taken to end where the console echoes it. Read 20 times, as only the pace of the pipe
/// decides. The control is the type with no prompt, in the first test.
#[test]
fn the_prompt_in_a_type_costs_no_c() {
    let mut documents = documents();
    documents["names"]["functions"][0]["returns"] =
        json!(format!("{}x *", "[decomp]> ".repeat(40)));
    for turn in 0..20 {
        let r = read(&documents);
        assert!(!r.sent.iter().any(|c| c.contains("[decomp]>")), "{turn}");
        assert!(
            r.c.contains(EXPORT) && r.c.contains("return"),
            "{turn}: {}",
            r.c
        );
        assert!(r.c.contains("not sent"), "{turn}: {}", r.c);
    }
}

/// A parameter named like the console's word for an error keeps its function's C and its name.
#[test]
fn a_parameter_named_like_an_error_keeps_the_c() {
    let mut documents = documents();
    documents["names"]["functions"][0]["params"][0]["name"] = json!("pERROR");
    let r = read(&documents);
    assert!(r.c.contains("*pERROR)"), "{}", r.c);
}

/// A function's name of two words is no argument of a command: none that takes a name is given it,
/// not for its comments, nor for what never returns, nor to load it, and its C is read by its
/// address. The control: the function's own name, given to each.
#[test]
fn a_name_of_two_words_is_given_to_no_command() {
    let image = Image::read(raw().clone()).expect("named's image");
    let at = image.export_address(&nid(EXPORT)).expect("exported");
    let measured = json!({"functions": {nid(EXPORT): {
        "address": format!("{at:#x}"),
        "forwarder": {"shape": "call-ud2"},
    }}});
    let given = |r: &Read, name: &str| -> Vec<String> {
        let takes = [format!("lo fu {name}"), format!("option noreturn {name}")];
        let sent = r.sent.iter().filter(|c| takes.contains(c));
        sent.cloned().collect()
    };
    let r = read_named(&documents(), EXPORT, measured.clone());
    let own = given(&r, EXPORT);
    assert!(own.iter().any(|c| c.starts_with("lo fu")), "{:#?}", r.sent);
    assert!(own.iter().any(|c| c.starts_with("option")), "{:#?}", r.sent);
    let r = read_named(&documents(), "two words", measured);
    assert_eq!(Vec::<String>::new(), given(&r, "two words"));
    assert!(r.c.contains("return"), "{}", r.c);
}
