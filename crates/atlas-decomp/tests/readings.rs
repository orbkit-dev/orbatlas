// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-27: a constant the C passes to a parameter reads by that parameter: strchr's character as
//! '.', by FreeBSD's page of a function of its name; a set's value by its names, flags OR'd and a
//! gap as its number. Over readings.c's module, whose callees are libkernel imports nothing
//! declares, and the pinned decomp. Each with its control: a parameter nothing reads, a value no
//! name covers, and the same module with no page and no binding, keep the numbers. ⚠ A missing
//! decomp or LLVM is a failure, never a skip.

use std::sync::OnceLock;

use atlas_decomp::c::{c_of, Given, Pseudo};
use atlas_decomp::decomp::{Decomp, Decompiler};
use atlas_decomp::ghidra_facts::{
    facts_with, Declarations, Declared, Libc, LibcDeclaration, LibcDeclared, LibcPages, Library,
    NoHeaders,
};
use atlas_decomp::listing::Naming;
use atlas_external::constants::{Families, Family};
use atlas_image::ghidra_image::{binary_image, destination};
use atlas_image::image::{self, Image};
use atlas_testkit::sce::{READINGS_EXPORTS, READINGS_IMPORTS};
use atlas_testkit::{nid, sha256};
use serde_json::{json, Map, Value};

fn raw() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| {
        let dir =
            std::env::temp_dir().join(format!("atlas-decomp-readings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let module = atlas_testkit::sce::build_readings(&dir).unwrap_or_else(|e| panic!("{e}"));
        let raw = std::fs::read(module).expect("readings.oelf");
        let _ = std::fs::remove_dir_all(&dir);
        raw
    })
}

fn naming() -> Naming<'static> {
    Naming {
        image: image::Naming {
            names: READINGS_EXPORTS
                .iter()
                .chain(READINGS_IMPORTS)
                .map(|n| (nid(n), n.to_string()))
                .collect(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Nothing declared, no family read.
struct Nothing;

impl Declarations for Nothing {
    fn declaration(
        &self,
        _: &Library,
        _: &str,
        _: Option<&str>,
    ) -> Result<(Declared, bool), String> {
        Err("nothing is declared".into())
    }
}

impl Families for Nothing {
    fn family(&self, tree: &str, _: &str, _: &str) -> Result<Family, String> {
        Err(format!("no tree {tree}"))
    }
}

/// FreeBSD's page of strchr, as libc-report reads it, and of nothing else: no prototype is given
/// from it, it is read for the constants alone.
struct StrchrPage;

impl LibcPages for StrchrPage {
    fn declared(&self, _: &str, _: &Value) -> Option<LibcDeclared> {
        None
    }

    fn unchecked(&self, _: &str, _: &str) -> Option<LibcDeclaration> {
        None
    }

    fn page(&self, name: &str) -> Option<LibcDeclaration> {
        (name == "strchr").then(|| LibcDeclaration {
            tree: "FreeBSD 11 @ 5ed7eb0d97ba".into(),
            page: "lib/libc/string/strchr.3:46".into(),
            returns: Some("char *".into()),
            params: vec![
                ("const char *".into(), Some("p".into())),
                ("int".into(), Some("ch".into())),
            ],
            variadic: false,
            prototype: "char *strchr(const char *p, int ch)".into(),
        })
    }
}

fn src() -> Value {
    json!([{"for": ["binding"], "kind": "reading", "image": "libSceReadings.sprx", "at": "0x0"}])
}

/// Two sets, with `bound` bound to the second argument of sceReadingsOpen and sceReadingsSetMode.
fn names(bound: bool) -> Map<String, Value> {
    let mut doc = json!({
        "constants": [
            {"set": "oflags", "kind": "flags", "values": [
                {"value": 0, "name": "O_RDONLY"},
                {"value": 1, "name": "O_WRONLY"},
                {"value": 2, "name": "O_RDWR"},
                {"value": 0x200, "name": "O_CREAT"},
            ]},
            {"set": "modes", "kind": "enum", "values": [
                {"value": 1, "name": "MODE_READ"},
                {"value": 2, "name": "MODE_WRITE"},
            ]},
        ],
    });
    if bound {
        doc["bindings"] = json!([
            {"set": "oflags", "function": "sceReadingsOpen", "param": 1, "sources": src()},
            {"set": "modes", "function": "sceReadingsSetMode", "param": 1, "sources": src()},
        ]);
    }
    doc.as_object().expect("an object").clone()
}

/// `name`'s C, over the module told the sets of `names` and, with `page`, strchr's page.
fn c(name: &str, names: &Map<String, Value>, page: bool) -> Pseudo {
    let image = Image::read(raw().clone()).expect("readings' image");
    let naming = naming();
    let written = binary_image(&image, &naming);
    let extern_base = written.extern_base;
    let measured = json!({"functions": {}});
    let lib = [Library {
        measured: &measured,
        names,
    }];
    let pages: Option<&dyn LibcPages> = page.then_some(&StrchrPage as &dyn LibcPages);
    let f = facts_with(
        &image,
        &naming,
        &lib,
        &written,
        &Nothing,
        &Libc {
            pages,
            types: &NoHeaders,
            families: &Nothing,
        },
    );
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

/// strchr's `int ch` is a character by FreeBSD's page: the C reads strchr(name,'.'), the token
/// keeping 0x2e and its instruction. The control: with no page, the number.
#[test]
fn strchrs_character_reads_as_a_character_by_its_page() {
    let p = c("sceReadingsDots", &names(false), true);
    let all = text(&p);
    assert!(all.contains("strchr(") && all.contains(",'.')"), "{all}");
    assert!(!all.contains("0x2e"), "{all}");
    let t = p
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| t.text == "'.'")
        .expect("the character");
    let r = t.reading.as_ref().expect("its reading");
    assert_eq!("0x2e", r.number);
    assert!(
        r.words.contains("strchr's argument 1 is `int ch`") && r.words.contains("strchr.3"),
        "{}",
        r.words
    );
    assert!(t.address.is_some(), "its instruction");

    let bare = text(&c("sceReadingsDots", &names(false), false));
    assert!(bare.contains(",0x2e)") && !bare.contains("'.'"), "{bare}");
}

/// A set bound to an argument names what is passed there: flags by a member, or OR'd with a gap
/// as its number; an enum's value by its member. The controls: a parameter nothing reads keeps
/// 0x2e, an enum's value no name covers keeps 7, and with no binding every number stays.
#[test]
fn a_bound_sets_value_reads_by_its_names() {
    let flags = text(&c("sceReadingsFlags", &names(true), true));
    assert!(flags.contains("sceReadingsOpen(param_1,O_RDWR)"), "{flags}");
    assert!(
        flags.contains("sceReadingsOpen(param_1,O_RDWR | O_CREAT | 0x1000)"),
        "{flags}"
    );
    assert!(flags.contains("sceReadingsOther(param_1,0x2e)"), "{flags}");
    let mode = text(&c("sceReadingsMode", &names(true), true));
    assert!(
        mode.contains("sceReadingsSetMode(param_1,MODE_WRITE)"),
        "{mode}"
    );
    assert!(mode.contains("sceReadingsSetMode(param_1,7)"), "{mode}");

    let flags = text(&c("sceReadingsFlags", &names(false), true));
    assert!(
        flags.contains("sceReadingsOpen(param_1,2)")
            && flags.contains("sceReadingsOpen(param_1,0x1202)"),
        "{flags}"
    );
    let mode = text(&c("sceReadingsMode", &names(false), true));
    assert!(mode.contains("sceReadingsSetMode(param_1,2)"), "{mode}");
}
