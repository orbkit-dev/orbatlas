// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-90: constants by their names in the C, over named.c's module and the pinned decomp. A set
//! is told as an enum of its base's size (decision-24), so a value returned, assigned or compared
//! reads by its name with no cast to the base; a set of flags combines its names, an enum's value
//! no member names stays a number. Sony's error codes, read from a store of the test's own (a
//! synthetic assembly, atlas-testkit's), read by name wherever the C prints one. Each with its
//! control: the same module with no set, a code the table lacks, and no store, keep the numbers.
//! ⚠ A missing decomp or LLVM is a failure, never a skip.

use std::sync::{Arc, OnceLock};

use atlas_choices::error_codes::ErrorCodes;
use atlas_decomp::c::{c_of, Given, Pseudo};
use atlas_decomp::decomp::{Decomp, Decompiler};
use atlas_decomp::ghidra_facts::{facts, Declarations, Declared, Library, Signature};
use atlas_decomp::listing::Naming;
use atlas_external::constants::{Families, Family};
use atlas_image::ghidra_image::{binary_image, destination};
use atlas_image::image::{self, Image};
use atlas_testkit::sce::{NAMED_EXPORTS, NAMED_IMPORTS};
use atlas_testkit::{nid, sha256};
use serde_json::{json, Map, Value};

fn raw() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("atlas-decomp-named-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let module = atlas_testkit::sce::build_named(&dir).unwrap_or_else(|e| panic!("{e}"));
        let raw = std::fs::read(module).expect("named.oelf");
        let _ = std::fs::remove_dir_all(&dir);
        raw
    })
}

fn naming() -> Naming<'static> {
    Naming {
        image: image::Naming {
            names: NAMED_EXPORTS
                .iter()
                .chain(NAMED_IMPORTS)
                .map(|n| (nid(n), n.to_string()))
                .collect(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Each function's names/ entry, as names/ gives it: its return and its parameters.
struct NamesEntries;

impl Declarations for NamesEntries {
    fn declaration(
        &self,
        library: &Library,
        nid_: &str,
        known: Option<&str>,
    ) -> Result<(Declared, bool), String> {
        let e = library
            .names
            .get("functions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|e| e["function"].as_str().is_some_and(|n| nid(n) == nid_))
            .ok_or_else(|| format!("{} has no names entry", known.unwrap_or(nid_)))?;
        let name = e["function"].as_str().unwrap_or("");
        let returns = e["returns"].as_str().unwrap_or("int32_t").to_string();
        let params: Vec<(String, Option<String>)> = e["params"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| {
                (
                    p["type"].as_str().unwrap_or("int32_t").to_string(),
                    p["name"].as_str().map(str::to_string),
                )
            })
            .collect();
        let list: Vec<String> = params
            .iter()
            .map(|(t, n)| format!("{t} {}", n.as_deref().unwrap_or("")))
            .collect();
        let list = if list.is_empty() {
            "void".to_string()
        } else {
            list.join(", ")
        };
        Ok((
            Declared {
                text: format!("{returns} {name}({list});"),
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

fn src(what: &str) -> Value {
    json!([{"for": [what], "kind": "reading", "image": "libSceNamed.sprx", "at": "0x0"}])
}

/// The module's names/: sceNamedGetStatus returning `status`, sceNamedFlags `flags`, and, with
/// `sets`, the set SceNamedStatus (an enum, of int32_t) and SceNamedFlags (flags, of uint32_t).
fn names(sets: bool, status: &str, flags: &str) -> Map<String, Value> {
    let mut doc = json!({
        "schema": "ps4-abi-names/1",
        "library": "libSceNamed",
        "functions": [
            {"function": "sceNamedGetStatus", "returns": status, "params": [], "sources": src("returns")},
            {"function": "sceNamedWait", "returns": "int32_t", "params": [], "sources": src("returns")},
            {"function": "sceNamedFlags", "returns": flags, "params": [], "sources": src("returns")},
            {"function": "sceNamedFail", "returns": "int32_t",
             "params": [{"name": "a", "type": "int32_t", "sources": src("name")}],
             "sources": src("returns")},
        ],
    });
    if sets {
        doc["constants"] = json!([
            {"set": "SceNamedStatus", "kind": "enum", "base": "int32_t", "values": [
                {"value": 0, "name": "SCE_NAMED_STATUS_NONE"},
                {"value": 1, "name": "SCE_NAMED_STATUS_RUNNING"},
                {"value": 2, "name": "SCE_NAMED_STATUS_DONE"},
            ]},
            {"set": "SceNamedFlags", "kind": "flags", "base": "uint32_t", "values": [
                {"value": 1, "name": "SCE_NAMED_FLAG_A"},
                {"value": 2, "name": "SCE_NAMED_FLAG_B"},
            ]},
        ]);
    }
    doc.as_object().expect("an object").clone()
}

fn with_sets() -> Map<String, Value> {
    names(true, "SceNamedStatus", "SceNamedFlags")
}

fn without_sets() -> Map<String, Value> {
    names(false, "int32_t", "uint32_t")
}

/// `name`'s C over the module told `names`, the error codes `errors` beside.
fn c(name: &str, names: &Map<String, Value>, errors: Option<Arc<ErrorCodes>>) -> Pseudo {
    let image = Image::read(raw().clone()).expect("named's image");
    let naming = naming();
    let written = binary_image(&image, &naming);
    let extern_base = written.extern_base;
    let measured = json!({"functions": {}});
    let lib = [Library {
        measured: &measured,
        names,
    }];
    let mut f = facts(&image, &naming, &lib, &written, &NamesEntries, &NoFamily);
    f.errors = errors;
    let mut d = Decompiler::new(Decomp::at(
        &atlas_testkit::pins::ghidra().unwrap_or_else(|e| panic!("{e}")),
    ));
    let sha = sha256(raw());
    d.open(&sha, written, f.commands.clone());
    let at = image.export_address(&nid(name)).expect("exported");
    let decompiled = d.decompile(&sha, at).unwrap_or_else(|e| panic!("{e}"));
    c_of(&decompiled, &f, &measured, &Given::default(), |to| {
        destination(&image, extern_base, to)
    })
}

fn text(p: &Pseudo) -> String {
    p.lines.iter().map(|l| l.text() + "\n").collect()
}

/// A store of the test's own at `dir`: one firmware whose shell library holds a synthetic
/// assembly with an enum ErrorCode of two invented codes; its table as the application reads it.
fn store(dir: &std::path::Path) -> Arc<ErrorCodes> {
    let lib = dir.join("system/common/lib");
    std::fs::create_dir_all(&lib).expect("mkdir");
    let assembly = atlas_testkit::cil::assembly(&[(
        "Sce.Vsh.Common",
        "ErrorCode",
        &[
            ("SCE_TINY_ERROR_ONE", 0x80ff_0001),
            ("SCE_TINY_ERROR_TWO", 0x80ff_0002),
        ],
    )]);
    std::fs::write(lib.join("Sce.Vsh.dll.sprx"), assembly).expect("written");
    Arc::new(ErrorCodes::read(dir))
}

/// AC1: a set told as an enum of its base's size: what sceNamedGetStatus returns reads by its
/// names with no cast, and the caller's comparison with 2 reads SCE_NAMED_STATUS_DONE; the value 3
/// none of the enum's members names stays 3, though its bits are two members'. The control: with
/// no set, the numbers.
#[test]
fn a_sets_value_reads_by_its_name_with_no_cast() {
    let status = text(&c("sceNamedGetStatus", &with_sets(), None));
    assert!(
        status.contains("SceNamedStatus sceNamedGetStatus"),
        "{status}"
    );
    for n in ["SCE_NAMED_STATUS_DONE", "SCE_NAMED_STATUS_RUNNING"] {
        assert!(status.contains(n), "{n}: {status}");
    }
    assert!(
        !status.contains("(int4)SVar") && !status.contains("(uint8)"),
        "{status}"
    );
    assert!(
        !status.contains("SCE_NAMED_STATUS_DONE|") && !status.contains("|SCE_NAMED_STATUS"),
        "{status}"
    );
    assert!(status.contains(" 3;") || status.contains("= 3"), "{status}");
    let wait = text(&c("sceNamedWait", &with_sets(), None));
    assert!(wait.contains("!= SCE_NAMED_STATUS_DONE"), "{wait}");
    assert!(!wait.contains("(int4)SVar"), "{wait}");

    let status = text(&c("sceNamedGetStatus", &without_sets(), None));
    assert!(!status.contains("SCE_NAMED"), "{status}");
    let wait = text(&c("sceNamedWait", &without_sets(), None));
    assert!(wait.contains("!= 2"), "{wait}");
}

/// AC3: a set of flags combines its names where decomp shows an OR: sceNamedFlags' 3 reads
/// SCE_NAMED_FLAG_B|SCE_NAMED_FLAG_A, its 1 SCE_NAMED_FLAG_A. The control: with no set, 3.
#[test]
fn a_set_of_flags_combines_its_names() {
    let flags = text(&c("sceNamedFlags", &with_sets(), None));
    assert!(
        flags.contains("SCE_NAMED_FLAG_B|SCE_NAMED_FLAG_A"),
        "{flags}"
    );
    assert!(flags.contains("SCE_NAMED_FLAG_A"), "{flags}");
    let plain = text(&c("sceNamedFlags", &without_sets(), None));
    assert!(!plain.contains("SCE_NAMED_FLAG"), "{plain}");
}

/// AC6: an error code of the store's assembly reads by its name wherever the C prints one:
/// returned, assigned to a local of no type of its own, passed to a call; its token keeps the
/// number and says where the name was read. The controls: a code the table lacks (0x80ff0099)
/// stays a number, and with no store the C is as decomp printed it.
#[test]
fn an_error_code_reads_by_its_name_wherever_it_is() {
    let dir = std::env::temp_dir().join(format!("atlas-decomp-named-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let codes = store(&dir);
    assert_eq!(2, codes.codes.len(), "{codes:?}");
    let p = c("sceNamedFail", &without_sets(), Some(codes));
    let all = text(&p);
    // Assigned to a local decomp types as nothing of its own, then returned.
    assert!(
        all.contains("iVar1 = SCE_TINY_ERROR_ONE;") && all.contains("return iVar1;"),
        "{all}"
    );
    assert!(all.contains("sceNamedReport(SCE_TINY_ERROR_ONE)"), "{all}");
    assert!(all.contains("iVar1 = SCE_TINY_ERROR_TWO;"), "{all}");
    assert!(all.contains("return -0x7f00ff67;"), "{all}");
    let t = p
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| t.text == "SCE_TINY_ERROR_ONE")
        .expect("the name");
    let r = t.reading.as_ref().expect("its reading");
    assert!(
        r.words
            .contains("Sce.Vsh.Common.ErrorCode in system/common/lib/Sce.Vsh.dll.sprx"),
        "{}",
        r.words
    );
    assert!(t.address.is_some(), "its instruction");

    let bare = text(&c("sceNamedFail", &without_sets(), None));
    assert!(!bare.contains("SCE_TINY"), "{bare}");
    let empty = dir.join("empty");
    std::fs::create_dir_all(&empty).expect("mkdir");
    let none = text(&c(
        "sceNamedFail",
        &without_sets(),
        Some(Arc::new(ErrorCodes::read(&empty))),
    ));
    assert_eq!(bare, none);
    let _ = std::fs::remove_dir_all(dir);
}
