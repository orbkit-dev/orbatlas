// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.8: the C as lines a person reads (ps4-abi's abi-session/src/code.rs), each line carrying
//! the addresses of the instructions it prints, so that the line selected works from the C as it
//! does from the listing (ATL-2.9's deviation). Over tiny.c's module and the pinned decomp.
//! ⚠ A missing decomp is a failure, never a skip.

use std::sync::OnceLock;

use atlas_decomp::c::{c_of, CLine, Given, Said};
use atlas_decomp::decomp::{Decomp, Decompiler};
use atlas_decomp::ghidra_facts::{facts, Declarations, Declared, Library};
use atlas_decomp::listing::{self, Jump, Line, Naming};
use atlas_external::constants::{Families, Family};
use atlas_image::ghidra_image::{binary_image, destination};
use atlas_image::image::{self, Image};
use atlas_testkit::{nid, sha256};
use serde_json::json;

fn raw() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("atlas-decomp-c-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
        let module = atlas_testkit::sce::build(&dir, &flags).unwrap_or_else(|e| panic!("{e}"));
        let raw = std::fs::read(module).expect("tiny.oelf");
        let _ = std::fs::remove_dir_all(&dir);
        raw
    })
}

fn naming() -> Naming<'static> {
    Naming {
        image: image::Naming {
            names: atlas_testkit::sce::EXPORTS
                .iter()
                .map(|n| (nid(n), n.to_string()))
                .collect(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Nothing declared, nothing bound: every prototype is Ghidra's guess.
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

/// `name`'s C read by the pinned decomp, told the facts of an image nothing declares, as lines,
/// and its listing.
fn read(name: &str) -> (Vec<CLine>, Vec<Line>) {
    let image = Image::read(raw().clone()).expect("tiny's image");
    let naming = naming();
    let written = binary_image(&image, &naming);
    let extern_base = written.extern_base;
    let measured = json!({"functions": {}});
    let empty = serde_json::Map::new();
    let lib = [Library {
        measured: &measured,
        names: &empty,
    }];
    let f = facts(&image, &naming, &lib, &written, &Nothing, &Nothing);
    let mut d = Decompiler::new(Decomp::at(
        &atlas_testkit::pins::ghidra().unwrap_or_else(|e| panic!("{e}")),
    ));
    let sha = sha256(raw());
    d.open(&sha, written, f.commands.clone());
    let at = image.export_address(&nid(name)).expect("exported");
    let decompiled = d.decompile(&sha, at).unwrap_or_else(|e| panic!("{e}"));
    let c = c_of(&decompiled, &f, &measured, &Given::default(), |to| {
        destination(&image, extern_base, to)
    });
    let listed = listing::list_export(&image, &nid(name), &naming).expect("lists");
    (c.lines, listed)
}

fn text(lines: &[CLine]) -> String {
    lines.iter().map(|l| l.text() + "\n").collect()
}

/// A line of the C selects the listing's lines of its addresses, and a line of the listing the C's
/// lines that print its instruction: sceTinyPassesSecond's call, one to one. The controls: a brace
/// selects no line of the listing, the prologue's `push` no line of the C, and the return line not
/// the call.
#[test]
fn the_line_selected_works_from_the_c_and_from_the_listing() {
    let (c, listed) = read("sceTinyPassesSecond");
    let call = c
        .iter()
        .find(|l| l.calls.iter().any(|x| x.name == "sceTinyTakesPath"))
        .unwrap_or_else(|| panic!("no call line:\n{}", text(&c)));
    assert!(
        matches!(&call.calls[0].jump, Some(Jump::Export { nids, .. }) if nids == &[nid("sceTinyTakesPath")]),
        "{:?}",
        call.calls
    );
    assert_eq!(1, call.addresses.len(), "{:x?}", call.addresses);

    // From the C: the listing's lines at the call line's addresses are the call instruction.
    let selected: Vec<&Line> = listed
        .iter()
        .filter(|l| l.address.is_some_and(|a| call.addresses.contains(&a)))
        .collect();
    assert_eq!(1, selected.len());
    assert!(
        selected[0].text().contains("call") && selected[0].text().contains("sceTinyTakesPath"),
        "{}",
        selected[0].text()
    );
    // From the listing: the call instruction selects the call line and no other.
    let at = selected[0].address.expect("an instruction");
    let back: Vec<&CLine> = c.iter().filter(|l| l.prints(at)).collect();
    assert_eq!(vec![call], back);

    // The controls.
    let brace = c.iter().find(|l| l.text().trim() == "{").expect("a brace");
    assert!(brace.addresses.is_empty(), "{:x?}", brace.addresses);
    let push = listed
        .iter()
        .find(|l| l.text().contains("push"))
        .and_then(|l| l.address)
        .expect("the prologue");
    assert!(c.iter().all(|l| !l.prints(push)), "{}", text(&c));
    let ret = c
        .iter()
        .find(|l| l.text().trim_start().starts_with("return"))
        .expect("a return line");
    assert!(
        !ret.addresses.is_empty() && !ret.prints(at),
        "{:x?}",
        ret.addresses
    );
    // The token printing the call carries the same address.
    let callee = call
        .tokens
        .iter()
        .find(|t| t.text == "sceTinyTakesPath")
        .expect("the callee's token");
    assert_eq!(Some(at), callee.address);
    // Nothing is known of either function: each is marked Ghidra's guess.
    assert!(matches!(call.calls[0].said, Said::Guess(_)));
}
