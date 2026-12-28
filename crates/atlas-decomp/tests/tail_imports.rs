// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.80: a function that ends in a jump to an import is read, whatever the size of its image,
//! as a call of it and a return. Over tail.c's module and the pinned decomp. The control of what was
//! refused is the same module with what its instructions say kept from decomp. ⚠ A missing decomp or
//! LLVM is a failure, never a skip.

use std::collections::BTreeSet;
use std::sync::Arc;

use atlas_decomp::decomp::{Decomp, Decompiled, Decompiler};
use atlas_decomp::listing::Naming;
use atlas_decomp::tables::Tables;
use atlas_decomp::tail_imports::TailImports;
use atlas_image::ghidra_image::{binary_image, BinaryImage};
use atlas_image::image::{self, Image};
use atlas_testkit::nid;
use atlas_testkit::sce::TAIL_EXPORTS;
use iced_x86::{Decoder, DecoderOptions};

/// The functions decomp refuses on its own.
const REFUSED: [&str; 8] = [
    "sceTailKnown",
    "sceTailUnknown",
    "sceTailOnly",
    "sceTailMaybe",
    "sceTailTwice",
    "sceTailSlot",
    "sceTailBare",
    "sceTailStops",
];

struct Module {
    image: Arc<Image>,
    written: BinaryImage,
    tables: Arc<Tables>,
}

fn module(large: bool) -> Module {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let built = atlas_testkit::sce::build_tail(&dir, large).unwrap_or_else(|e| panic!("{e}"));
    let image = Image::read(std::fs::read(built).expect("tail.oelf")).expect("tail's image");
    let imports = ["sceTailImported", "sceTailStubless", "sceTailNever"];
    let naming = Naming {
        image: image::Naming {
            names: (TAIL_EXPORTS.iter().chain(&imports))
                .map(|n| (nid(n), n.to_string()))
                .collect(),
            ..Default::default()
        },
        ..Default::default()
    };
    let written = binary_image(&image, &naming);
    let relocated = atlas_decomp::cells::relocated(&image, &written);
    let image = Arc::new(image);
    let tables = Arc::new(Tables::new(Arc::clone(&image), relocated));
    Module {
        image,
        written,
        tables,
    }
}

impl Module {
    fn at(&self, name: &str) -> u64 {
        match name {
            "tail_inside" => self.image.unexported_starts().next().expect("tail_inside"),
            _ => self.image.export_address(&nid(name)).expect("exported"),
        }
    }

    /// What decomp reads of `names`, one after another in one process, and what it was sent; without
    /// `told`, what the image's instructions say is kept from it.
    fn read(&self, names: &[&str], told: bool) -> (Vec<Result<Arc<Decompiled>, String>>, String) {
        let dir = atlas_testkit::temp::TempDir::new().expect("trace directory");
        let trace = dir.join("trace.txt");
        let root = atlas_testkit::pins::ghidra().unwrap_or_else(|e| panic!("{e}"));
        let mut d = Decompiler::new(Decomp {
            trace: Some(trace.clone()),
            ..Decomp::at(&root)
        });
        let commands = [
            "parse line extern int4 sceTailImported(int4 first, int4 second);",
            "option noreturn sceTailNever",
        ];
        let inside = format!("fn_{:x}", self.at("tail_inside"));
        d.open_recovering(
            "tail",
            self.written.clone(),
            commands.map(String::from).to_vec(),
            BTreeSet::from([inside]),
        );
        if told {
            d.set_tables("tail", self.tables.clone());
        }
        let read = |n: &&str| d.decompile("tail", self.at(n)).map_err(|e| e.to_string());
        let read = names.iter().map(read).collect();
        (read, std::fs::read_to_string(&trace).expect("the trace"))
    }

    fn c(&self, name: &str) -> String {
        match self.read(&[name], true).0.remove(0) {
            Ok(d) => d.c.clone(),
            Err(e) => panic!("{name}: {e}"),
        }
    }
}

/// `c` after its first line's name.
fn body(c: &str) -> &str {
    c.split_once('(').expect("a function").1
}

/// Each is refused for the import's address, and read once the jump is a call.
#[test]
fn a_function_that_ends_in_a_jump_to_an_import_is_read() {
    let m = module(false);
    let names = [&REFUSED[..], &["tail_inside"]].concat();
    for (name, own) in names.iter().zip(m.read(&names, false).0) {
        let why = own.expect_err(name);
        assert!(why.contains("are not mapped"), "the control: {name}: {why}");
    }
    for (name, read) in names.iter().zip(m.read(&names, true).0) {
        let c = read.unwrap_or_else(|e| panic!("{name}: {e}")).c.clone();
        let import = match *name {
            "sceTailUnknown" | "sceTailOnly" => nid("sceTailNameless"),
            "sceTailBare" => "sceTailStubless".into(),
            "sceTailStops" => "sceTailNever".into(),
            _ => "sceTailImported".to_string(),
        };
        assert!(c.contains(&format!("{import}(")), "{name}: {c}");
        assert!(!c.contains("WARNING: T") && !c.contains("0x1200"), "{c}");
    }
}

/// The jump reads as an ordinary call of the import does, by the prototype it was given. The controls:
/// the import nothing is known of takes what the registers hold and gives no value back.
#[test]
fn the_jump_reads_as_an_ordinary_call_of_the_import() {
    let m = module(false);
    let ordinary = m.c("sceTailOrdinary");
    assert!(
        ordinary.contains("int4 param_1") && ordinary.contains("(param_1,0x7001001)"),
        "{ordinary}"
    );
    assert_eq!(body(&ordinary), body(&m.c("sceTailKnown")));
    assert!(m.c("sceTailSlot").contains("int4 param_1"));
    let unknown = m.c("sceTailUnknown");
    assert!(
        unknown.contains("xunknown8 param_1")
            && unknown.contains("(param_1,0x7001002);\n  return;"),
        "{unknown}"
    );
    let stops = m.c("sceTailStops");
    assert!(
        stops.contains("does not return") && !stops.contains("return;"),
        "{stops}"
    );
}

/// The import's value is given back on the path that jumps, beside the function's own on the other;
/// two jumps with an argument each keep both.
#[test]
fn a_conditional_jump_to_an_import_keeps_both_paths() {
    let m = module(false);
    let c = m.c("sceTailMaybe");
    assert!(
        c.contains("return 0x70010ff;") && c.contains("iVar1 = sceTailImported("),
        "{c}"
    );
    assert!(c.contains("return iVar1;"), "{c}");
    let c = m.c("sceTailTwice");
    assert!(c.contains("0x7001004") && c.contains("0x7001005"), "{c}");
}

/// What decomp reads on its own stays as it is, also after a function that ends in such a jump in the
/// same process: every function of the module whose imports are far, and in the other those with no
/// such jump, a jump into another function and through a variable among them, and the caller of one.
/// The control of the caller: in the large module it is told the parameters of what it calls.
#[test]
fn what_is_read_on_its_own_does_not_change() {
    let c = |m: &Module, names: &[&str], told: bool| -> Vec<String> {
        (m.read(names, told).0.into_iter())
            .map(|r| r.map_or_else(|e| e, |d| d.c.clone()))
            .collect()
    };
    let large = module(true);
    let all = [TAIL_EXPORTS, &["tail_inside"]].concat();
    let own = c(&large, &all, false);
    assert!(own.iter().all(|c| c.contains('{')), "{own:?}");
    assert_eq!(own, c(&large, &all, true));

    let small = module(false);
    let read: Vec<&str> = (TAIL_EXPORTS.iter().copied())
        .filter(|n| !REFUSED.contains(n))
        .collect();
    let own = c(&small, &read, false);
    assert!(own.iter().all(|c| c.contains('{')), "{own:?}");
    assert_eq!(own, c(&small, &read, true));
    let after = c(&small, &[&["tail_inside"], &read[..]].concat(), true);
    assert_eq!(own, after[1..]);
    let caller = |m| c(m, &["sceTailCaller"], true).remove(0);
    assert!(caller(&small).contains("sceTailCaller(void)"));
    assert!(caller(&large).contains("sceTailCaller(int4 param_1)"));
}

/// Such a jump is nothing wrong in a reading: the function is read once, as one with no jump is, and
/// each address of its C is of an instruction of the image. The control: a function with a call.
#[test]
fn it_starts_no_second_reading() {
    let m = module(false);
    for name in [
        "sceTailOrdinary",
        "sceTailKnown",
        "sceTailMaybe",
        "sceTailSlot",
    ] {
        let (read, sent) = m.read(&[name], true);
        let count = |c: &str| sent.lines().filter(|l| *l == c).count();
        assert_eq!(1, count("decompile"), "{name}: {sent}");
        assert_eq!(1, count(&format!("lo fu {name}")), "{name}: {sent}");
        let read = read[0].as_ref().expect(name);
        let at: BTreeSet<u64> = read.tokens.iter().filter_map(|t| t.address).collect();
        assert!(!at.is_empty());
        for a in at {
            let start = m.tables.holder(a);
            let code = m.image.bytes_from(start).expect("code");
            let mut code = Decoder::with_ip(64, &code, start, DecoderOptions::NONE);
            assert!(code.iter().take(16).any(|i| i.ip() == a), "{name}: {a:#x}");
        }
    }
}

/// decomp takes a jump of more than 0xffff bytes for a call itself: that one is left to it.
#[test]
fn only_a_jump_decomp_would_follow_is_a_call() {
    let m = module(false);
    let base = m.written.extern_base;
    let near = TailImports::of(&m.image, base);
    assert_eq!(5, near.calls().len(), "three stubs and two slots: {near:?}");
    let known = m.at("sceTailSlot") + 5;
    let stub = near.calls()[&known];
    assert_eq!(Some(&stub), near.calls().get(&stub), "its first stub");
    let variable = m.at("sceTailVariable");
    assert!(!near.calls().contains_key(&variable));
    // sceTailImported is the first import.
    let limit = stub + 0xffff;
    assert!(TailImports::of(&m.image, limit).calls().contains_key(&stub));
    let far = TailImports::of(&m.image, limit + 1);
    assert!(!far.calls().contains_key(&stub), "the control: {far:?}");
    // Nor is it the first import's distance that counts, where the jump is to a later one.
    let bare = m.at("sceTailBare") + 5;
    let later = near.calls()[&bare] - base;
    assert!(later > 0, "it has no stub: {near:?}");
    let limit = bare + 0xffff - later;
    let called = |base| TailImports::of(&m.image, base).calls().contains_key(&bare);
    assert!(called(limit) && !called(limit + 1));
    let large = module(true);
    let none = TailImports::of(&large.image, large.written.extern_base);
    assert!(none.calls().is_empty());
}
