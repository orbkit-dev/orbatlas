// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-24: the stack protector the compiler inserts, recognised by its exact pattern in the
//! instructions and folded in the C into one line. Over canary.c's module, built with
//! -fstack-protector-strong by the pinned LLVM, and the pinned decomp. ⚠ A missing tool is a
//! failure, never a skip.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use atlas_choices::annotations::Storage;
use atlas_decomp::c::{c_of, Given, Pseudo};
use atlas_decomp::compiler::{self, Guard, StackProtector};
use atlas_decomp::decomp::{Annotated, Decomp, Decompiler, Rename};
use atlas_decomp::ghidra_facts::{facts, Declarations, Declared, Library};
use atlas_decomp::listing::Naming;
use atlas_external::constants::{Families, Family};
use atlas_image::ghidra_image::{binary_image, destination};
use atlas_image::image::{self, Image};
use atlas_testkit::{nid, sha256};
use serde_json::json;

fn raw() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("atlas-decomp-canary-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let module = atlas_testkit::sce::build_canary(&dir).unwrap_or_else(|e| panic!("{e}"));
        let raw = std::fs::read(module).expect("canary.oelf");
        let _ = std::fs::remove_dir_all(&dir);
        raw
    })
}

fn image() -> Image {
    Image::read(raw().clone()).expect("canary's image")
}

fn guard(image: &Image) -> Guard {
    Guard::of(image, &atlas_decomp::objects::exported(raw(), image))
}

fn naming() -> Naming<'static> {
    let names = atlas_testkit::sce::CANARY_EXPORTS
        .iter()
        .chain(&["clock_gettime", "__stack_chk_fail", "__stack_chk_guard"])
        .map(|n| (nid(n), n.to_string()))
        .collect();
    Naming {
        image: image::Naming {
            names,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn protector(name: &str) -> Option<StackProtector> {
    let image = image();
    let at = image.export_address(&nid(name)).expect("exported");
    compiler::stack_protector(&image, at, &guard(&image))
}

/// Nothing declared: every prototype is Ghidra's guess.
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

/// `name`'s C read by the pinned decomp, with its fold where it has one.
fn c(name: &str) -> Pseudo {
    c_given(name, &[], false)
}

/// As [`c`], decomp told `more` besides what the facts tell it.
/// As [`c`], decomp told clock_gettime's prototype over the structure it fills, and a person's
/// name for that local at -0x28, as the application tells it a FreeBSD header's `timespec` and
/// annotations/' `ts` (ATL-24's regression of 2026-10-08).
fn c_named(name: &str) -> Pseudo {
    c_given(
        name,
        &[
            "parse line struct CanaryTime { int8 sec; int8 nsec; };",
            "parse line extern int4 clock_gettime(int4 clock, CanaryTime *t);",
        ],
        true,
    )
}

/// `name`'s C, decomp told `more` besides the facts, and, where `named`, a person's name for the
/// local at -0x28.
fn c_given(name: &str, more: &[&str], named: bool) -> Pseudo {
    let image = image();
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
    let mut commands = f.commands.clone();
    commands.extend(more.iter().map(|c| c.to_string()));
    let at = image.export_address(&nid(name)).expect("exported");
    let mut annotated = Annotated::default();
    if named {
        annotated.renames.insert(
            at,
            vec![Rename {
                storage: Storage::Stack { offset: -0x28 },
                name: "ts".into(),
                ty: None,
                array: None,
            }],
        );
    }
    d.open_annotated(&sha, written, commands, Default::default(), annotated);
    let decompiled = d.decompile(&sha, at).unwrap_or_else(|e| panic!("{e}"));
    let mut p = c_of(&decompiled, &f, &measured, &Given::default(), |to| {
        destination(&image, extern_base, to)
    });
    if let Some(sp) = compiler::stack_protector(&image, at, &guard(&image)) {
        p.folds.extend(compiler::fold(&p, &sp));
    }
    p
}

fn text(p: &Pseudo) -> String {
    p.lines.iter().map(|l| l.text() + "\n").collect()
}

/// The compiler's canary is the pattern, read from the instructions: the guard imported from
/// libkernel by its NID, stored at rbp-0x10 (decomp's -0x18), compared before the return,
/// __stack_chk_fail and ud2; and the same written out. The controls: a function with no canary,
/// the same pattern over another global, and one with a return that compares nothing, have none.
#[test]
fn the_compilers_canary_is_recognised_by_its_instructions() {
    let image = image();
    let g = guard(&image);
    assert!(g.at.is_empty(), "the guard is imported: {g:?}");
    assert_eq!(1, g.through.len(), "its GOT slot: {g:?}");
    for name in ["sceCanaryTime", "sceCanaryExact"] {
        let sp = protector(name).unwrap_or_else(|| panic!("{name}: no stack protector"));
        assert_eq!(("rbp-0x10", -0x18), (sp.slot.as_str(), sp.offset), "{name}");
        // The entry's read, the store, the compare's read, the compare, the branch, the call and
        // ud2, and the address loaded once.
        assert_eq!(8, sp.instructions.len(), "{name}: {:x?}", sp.instructions);
        assert_eq!(2, sp.reads.len(), "{name}: {:x?}", sp.reads);
    }
    // An instruction scheduled between the guard's read and the compare is no part of it.
    let sp = protector("sceCanaryScheduled").expect("scheduled: still the pattern");
    let at = image
        .export_address(&nid("sceCanaryScheduled"))
        .expect("exported");
    let insns = image.decode(at, 64).expect("decodes");
    let cmp = insns
        .iter()
        .position(|x| x.mnemonic() == iced_x86::Mnemonic::Cmp)
        .expect("the compare");
    assert!(!sp.instructions.contains(&insns[cmp - 1].ip()), "{sp:x?}");
    assert!(sp.instructions.contains(&insns[cmp - 2].ip()), "{sp:x?}");
    assert_eq!(8, sp.instructions.len(), "{:x?}", sp.instructions);
    for name in [
        "sceCanaryPlain",
        "sceCanaryOtherGlobal",
        "sceCanaryUnchecked",
    ] {
        assert_eq!(None, protector(name), "{name}");
    }
    // The control of the guard: told no guard, the compiler's canary is none either.
    let at = image
        .export_address(&nid("sceCanaryTime"))
        .expect("exported");
    assert_eq!(
        None,
        compiler::stack_protector(&image, at, &Guard::default())
    );
}

/// Folded, the C of the compiler's canary is its call and its return under one line naming the
/// slot; the lines it hides print the protector's instructions alone, every line printing one of
/// them is hidden, and the line shown carries their addresses, so the listing still selects it.
/// The controls: the C of a function with no canary has no fold, and a use of the canary's local
/// on a line it does not hide folds nothing.
#[test]
fn the_canary_folds_into_one_line_of_the_c() {
    for name in ["sceCanaryTime", "sceCanaryExact"] {
        let p = c(name);
        let sp = protector(name).expect("a stack protector");
        let [fold] = p.folds.as_slice() else {
            panic!("{name}: no fold of\n{}", text(&p));
        };
        let shown = compiler::folded_text(&p).join("\n");
        println!("{name}:\n{}\nfolded:\n{shown}", text(&p));
        assert_eq!(
            "/* stack protector: canary at rbp-0x10 (compiler) */",
            fold.line.text().trim()
        );
        assert!(shown.contains("clock_gettime("), "{shown}");
        assert!(shown.contains("return "), "{shown}");
        for gone in [
            "__stack_chk_fail",
            "f7uOxY9mM1U",
            "__stack_chk_guard",
            "ud2",
        ] {
            assert!(!shown.contains(gone), "{gone} in\n{shown}");
        }
        // The line→address map: what is hidden prints the protector alone, and nothing kept
        // prints any of it.
        let hidden: BTreeSet<usize> = fold.hidden.iter().copied().collect();
        for (k, l) in p.lines.iter().enumerate() {
            let ours = l.addresses.iter().any(|a| sp.instructions.contains(a));
            if hidden.contains(&k) {
                assert!(
                    l.addresses.iter().all(|a| sp.instructions.contains(a)),
                    "{}",
                    l.text()
                );
            } else {
                assert!(!ours, "kept, printing the protector: {}", l.text());
            }
        }
        let printed: BTreeSet<u64> = p.lines.iter().flat_map(|l| l.addresses.clone()).collect();
        let theirs: BTreeSet<u64> = sp.instructions.intersection(&printed).copied().collect();
        assert!(!theirs.is_empty());
        assert!(theirs.iter().all(|a| fold.line.prints(*a)), "{theirs:x?}");
        assert_eq!(compiler::CANARY, fold.role);

        // The control: the canary's local used on a kept line.
        let mut p = p.clone();
        let local = p
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .find(|t| t.local == Some(fold.slot))
            .cloned()
            .expect("the canary's local");
        let kept = (0..p.lines.len())
            .find(|k| !hidden.contains(k) && p.lines[*k].text().contains("return"))
            .expect("the return");
        p.lines[kept].tokens.push(local);
        assert_eq!(None, compiler::fold(&p, &sp), "{name}");
    }
    for name in [
        "sceCanaryPlain",
        "sceCanaryOtherGlobal",
        "sceCanaryUnchecked",
    ] {
        assert!(c(name).folds.is_empty(), "{name}");
    }
}

/// ATL-24's regression of 2026-10-08: told the type of the structure whose address escapes and a
/// person's name for it, decomp can tell no pointer reaches the canary's slot, and keeps the canary
/// as a value of no storage: the store and the slot's read gone, `iVar2 = __stack_chk_guard;`
/// printed at the function's entry and no instruction else. The protector still folds into its
/// one line, every other line printing its instructions hidden, our prototype comment kept above
/// it. The controls: the same C with that line printing an instruction of the body folds nothing,
/// and so does the value used on a kept line; the C before the name keeps the canary in its slot.
#[test]
fn a_canary_decomp_keeps_nowhere_folds_too() {
    let name = "sceCanaryTime";
    let sp = protector(name).expect("a stack protector");
    let entry = image().export_address(&nid(name)).expect("exported");
    let p = c_named(name);
    let shown = compiler::folded_text(&p).join("\n");
    println!("{}\nfolded:\n{shown}", text(&p));
    let store = p
        .lines
        .iter()
        .position(|l| l.text().contains("= __stack_chk_guard"))
        .expect("the canary's store");
    let value = p.lines[store]
        .tokens
        .iter()
        .find(|t| t.kind == atlas_decomp::decomp::TokenKind::Variable)
        .expect("the canary")
        .clone();
    assert_eq!(None, value.local, "kept nowhere:\n{}", text(&p));
    assert_eq!(vec![entry], p.lines[store].addresses);
    let [fold] = p.folds.as_slice() else {
        panic!("no fold of\n{}", text(&p));
    };
    assert_eq!(
        "/* stack protector: canary at rbp-0x10 (compiler) */",
        fold.line.text().trim()
    );
    for gone in ["__stack_chk_fail", "__stack_chk_guard", &value.text] {
        assert!(!shown.contains(gone), "{gone} in\n{shown}");
    }
    let kept: Vec<&str> = shown.lines().map(str::trim).collect();
    let at = kept
        .iter()
        .position(|l| l.starts_with("/* stack protector"))
        .expect("the fold's line");
    assert!(kept[at - 1].starts_with("/* prototype: "), "{shown}");
    assert!(kept[at + 1].starts_with("clock_gettime("), "{shown}");
    assert!(kept[at + 2].starts_with("return "), "{shown}");
    // The line→address map: a hidden line prints the protector alone, or is the value's store at
    // the entry; nothing kept prints any of it, and the fold's line carries them.
    let hidden: BTreeSet<usize> = fold.hidden.iter().copied().collect();
    assert!(hidden.contains(&store));
    for (k, l) in p.lines.iter().enumerate() {
        if hidden.contains(&k) {
            assert!(
                k == store || l.addresses.iter().all(|a| sp.instructions.contains(a)),
                "{}",
                l.text()
            );
        } else {
            assert!(
                !l.addresses.iter().any(|a| sp.instructions.contains(a)),
                "kept, printing the protector: {}",
                l.text()
            );
        }
        if hidden.contains(&k) {
            assert!(
                l.addresses.iter().all(|a| fold.line.prints(*a)),
                "{}",
                l.text()
            );
        }
    }

    // The controls: the store printing an instruction of the body, the value used on a kept line,
    // and the C before the person's name.
    let mut moved = p.clone();
    let call = p
        .lines
        .iter()
        .find(|l| l.text().contains("clock_gettime("))
        .expect("the call");
    moved.lines[store].addresses = vec![call.addresses[0]];
    assert_eq!(None, compiler::fold(&moved, &sp));
    let mut used = p.clone();
    let ret = (0..used.lines.len())
        .find(|k| !hidden.contains(k) && used.lines[*k].text().contains("return"))
        .expect("the return");
    used.lines[ret].tokens.push(value);
    assert_eq!(None, compiler::fold(&used, &sp));
    let before = c_given(name, &[], false);
    assert!(before
        .lines
        .iter()
        .any(|l| l.text().contains("= __stack_chk_guard")
            && l.tokens.iter().any(|t| t.local == Some(fold.slot))));
}
