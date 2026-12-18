// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi's ABI-81, decision-25: decomp driven from atlas-decomp (ps4-abi's tests/decomp.rs,
//! ATL-5.8). The tests prove that a function's C and its tokens come back, each token of an op with
//! the address of its instruction, that every failure (a timeout, a crash, a garbage image, a bad
//! address, a command decomp refuses) is a result naming why, and that the caller's commands reach
//! decomp. Nothing here checks what Ghidra infers. ⚠ A missing decomp is a failure, never a skip.
//! ps4-abi's check that the console's libSceIme decompiles in under 5 s reads the store: it is
//! tests/store.rs (ATL-5.11).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use atlas_choices::annotations::{Register, Storage};
use atlas_decomp::decomp::{Annotated, Decomp, Decompiler, Failure, Rename, TokenKind};
use atlas_image::ghidra_image::{binary_image, BinaryImage};
use atlas_image::image::{Image, Naming};
use atlas_testkit::{nid, sha256};

/// The pinned decomp, where `cargo xtask bootstrap` built it (decision-2).
fn ghidra() -> Decomp {
    Decomp::at(&atlas_testkit::pins::ghidra().unwrap_or_else(|e| panic!("{e}")))
}

/// tiny.c's module, built with `.eh_frame_hdr` so that its hidden functions are named.
fn tiny() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
        let module = atlas_testkit::sce::build(&dir, &flags).unwrap_or_else(|e| panic!("{e}"));
        let raw = std::fs::read(module).expect("tiny.oelf");
        let _ = std::fs::remove_dir_all(dir);
        raw
    })
}

fn tiny_image() -> BinaryImage {
    let naming = Naming {
        names: atlas_testkit::sce::EXPORTS
            .iter()
            .map(|n| (nid(n), n.to_string()))
            .collect(),
        ..Default::default()
    };
    binary_image(&Image::read(tiny().clone()).expect("tiny's image"), &naming)
}

/// The address of every function export of `raw`, once each.
fn export_addresses(raw: &[u8]) -> BTreeSet<u64> {
    let elf = atlas_image::sce::unwrap_self(raw.to_vec()).expect("an ELF");
    atlas_image::sce::SceImage::parse(&elf)
        .expect("an SCE image")
        .exports
        .iter()
        .filter(|e| e.is_function)
        .map(|e| e.address)
        .collect()
}

fn tiny_export(name: &str) -> u64 {
    let nid = nid(name);
    atlas_image::sce::SceImage::parse(tiny())
        .expect("an SCE image")
        .exports
        .iter()
        .find(|e| e.nid == nid && e.is_function)
        .unwrap_or_else(|| panic!("{name} is exported"))
        .address
}

fn open_tiny(commands: &[&str]) -> (Decompiler, String) {
    let mut d = Decompiler::new(ghidra());
    let sha = sha256(tiny());
    d.open(
        &sha,
        tiny_image(),
        commands.iter().map(|c| c.to_string()).collect(),
    );
    (d, sha)
}

/// Criterion 1, the normal case: tiny.c's `return path[0] + 5;` as C and as coloured tokens, and
/// every export of tiny from one process. The control: another address is another function.
#[test]
fn a_function_comes_back_as_c_and_tokens() {
    let (mut d, sha) = open_tiny(&[]);
    let at = tiny_export("sceTinyTakesPath");
    let f = d.decompile(&sha, at).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        "int4 sceTinyTakesPath(char *param_1)\n\n{\n  return *param_1 + 5;\n}",
        f.c
    );
    assert_eq!(
        ("sceTinyTakesPath", at, false),
        (&*f.name, f.address, f.by_address)
    );
    let kind = |text: &str| {
        f.tokens
            .iter()
            .find(|t| t.text == text)
            .map(|t| t.kind)
            .unwrap_or_else(|| panic!("no token {text:?}: {:?}", f.tokens))
    };
    assert_eq!(TokenKind::Type, kind("int4"));
    assert_eq!(TokenKind::Function, kind("sceTinyTakesPath"));
    assert_eq!(TokenKind::Parameter, kind("param_1"));
    assert_eq!(TokenKind::Keyword, kind("return"));
    assert_eq!(TokenKind::Constant, kind("5"));
    assert_eq!(TokenKind::Operator, kind("+"));
    assert_eq!(TokenKind::Syntax, kind("{"));

    let pid = d.pid(&sha).expect("decomp runs");
    let other = d
        .decompile(&sha, tiny_export("sceTinyPassesSecond"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_ne!(f.c, other.c);
    assert!(other.c.contains("sceTinyTakesPath("), "{}", other.c);
    for at in export_addresses(tiny()) {
        let f = d
            .decompile(&sha, at)
            .unwrap_or_else(|e| panic!("{at:#x}: {e}"));
        assert!(!f.c.is_empty() && !f.tokens.is_empty());
    }
    assert_eq!(Some(pid), d.pid(&sha), "one process for the whole image");
    // The data import is named by the driver.
    let reads = d
        .decompile(&sha, tiny_export("fnReadsExternal"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(reads.c.contains("gTinyExternal"), "{}", reads.c);
}

/// A name at several addresses: the PLT entry of sceTinyHelper shares its name with the import's
/// synthetic address, so whichever `lo fu` does not find is loaded by address, under the name. The
/// synthetic address holds no byte: decomp refuses it, which is the bad address control.
#[test]
fn a_bad_address_is_refused_with_decomps_reason() {
    let (mut d, sha) = open_tiny(&[]);
    let image = tiny_image();
    let named: Vec<u64> = image
        .xml
        .lines()
        .filter(|l| l.contains("name=\"sceTinyHelper\""))
        .map(|l| {
            let at = l
                .split("offset=\"0x")
                .nth(1)
                .and_then(|s| s.split('"').next());
            u64::from_str_radix(at.expect("an offset"), 16).expect("hex")
        })
        .collect();
    assert_eq!(2, named.len(), "{named:?}");
    let (plt, synthetic): (Vec<u64>, Vec<u64>) =
        named.iter().partition(|a| **a < image.extern_base);
    let f = d.decompile(&sha, plt[0]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!("sceTinyHelper", f.name);
    match d.decompile(&sha, synthetic[0]) {
        Err(Failure::Refused { command, output }) => {
            assert!(command.contains("sceTinyHelper"), "{command}");
            assert!(output.contains("not mapped"), "{output}");
        }
        other => panic!("{other:?}"),
    }
    match d.decompile(&sha, 0xdead_0000) {
        Err(Failure::Refused { command, output }) => {
            assert_eq!("load addr 0xdead0000", command);
            assert!(output.contains("not mapped"), "{output}");
        }
        other => panic!("{other:?}"),
    }
    // A refusal leaves the process running: the next function is answered by the same one.
    let pid = d.pid(&sha);
    assert!(d.decompile(&sha, tiny_export("sceTinyLogs")).is_ok());
    assert_eq!(pid, d.pid(&sha));
    // An image never opened is a result too.
    assert!(matches!(d.decompile("0000", 0), Err(Failure::Start(_))));
}

/// A step that takes longer than its budget is a timeout, and the process is replaced on the next
/// call. The control: the same function with the default budget.
#[test]
fn a_timeout_is_a_result_and_the_next_call_restarts() {
    let (mut d, sha) = open_tiny(&[]);
    let first = d
        .decompile(&sha, tiny_export("sceTinyLogs"))
        .unwrap_or_else(|e| panic!("{e}"));
    let pid = d.pid(&sha).expect("decomp runs");
    let at = tiny_export("sceTinyErrnoWrapper");
    d.set_timeout(Duration::from_nanos(1));
    match d.decompile(&sha, at) {
        Err(Failure::Timeout { command, after }) => {
            assert_eq!("lo fu sceTinyErrnoWrapper", command);
            assert_eq!(Duration::from_nanos(1), after);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(None, d.pid(&sha), "the process was killed");
    assert!(d.cached(&sha, at).is_none(), "a failure is not cached");
    // What was decompiled before the timeout is still served.
    assert!(Arc::ptr_eq(
        &first,
        &d.decompile(&sha, tiny_export("sceTinyLogs"))
            .expect("cached")
    ));
    d.set_timeout(atlas_decomp::decomp::DEFAULT_TIMEOUT);
    let f = d.decompile(&sha, at).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!("sceTinyErrnoWrapper", f.name);
    assert_ne!(Some(pid), d.pid(&sha));
}

/// decomp killed between two functions, decomp crashing on a command, and an image decomp cannot
/// read: each a result naming why. The control after the kill: the next call restarts it.
#[test]
fn a_crash_or_a_garbage_image_is_a_result() {
    let (mut d, sha) = open_tiny(&[]);
    let at = tiny_export("sceTinyTakesPath");
    d.decompile(&sha, tiny_export("sceTinyLogs"))
        .unwrap_or_else(|e| panic!("{e}"));
    let pid = d.pid(&sha).expect("decomp runs");
    let killed = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status()
        .expect("kill runs");
    assert!(killed.success());
    match d.decompile(&sha, at) {
        Err(Failure::Died {
            command, status, ..
        }) => {
            assert_eq!("lo fu sceTinyTakesPath", command);
            assert_eq!("signal 9", status);
        }
        other => panic!("{other:?}"),
    }
    let f = d.decompile(&sha, at).unwrap_or_else(|e| panic!("{e}"));
    assert!(f.c.contains("+ 5"), "{}", f.c);

    // decomp segfaults on `load file` of a file that is not there.
    let (mut d, sha) = open_tiny(&[
        "clear architecture",
        "load file /nonexistent/atlas-decomp.xml",
    ]);
    match d.decompile(&sha, at) {
        Err(Failure::Died {
            command, status, ..
        }) => {
            assert_eq!("load file /nonexistent/atlas-decomp.xml", command);
            assert_eq!("signal 11", status);
        }
        other => panic!("{other:?}"),
    }

    let mut d = Decompiler::new(ghidra());
    let garbage = BinaryImage {
        xml: "<binaryimage arch=\"x86:LE:64:default:gcc\">\n<bytechunk space=\"ram\" offset=\"0x0\">zz"
            .into(),
        ..tiny_image()
    };
    d.open("garbage", garbage, Vec::new());
    match d.decompile("garbage", at) {
        Err(Failure::Refused { command, output }) => {
            assert!(command.starts_with("restore "), "{command}");
            assert!(output.contains("Decoding ERROR"), "{output}");
        }
        other => panic!("{other:?}"),
    }
}

/// The hook ps4-abi ABI-80 fills: commands run in order before any function. `option noreturn` changes the
/// C, and without it the same function returns; a command decomp refuses is a result naming it.
#[test]
fn the_callers_commands_reach_decomp() {
    let at = tiny_export("sceTinyPassesSecond");
    let (mut d, sha) = open_tiny(&[]);
    let plain = d.decompile(&sha, at).unwrap_or_else(|e| panic!("{e}"));
    assert!(!plain.c.contains("does not return"), "{}", plain.c);
    let commands = vec!["option noreturn sceTinyTakesPath".to_string()];
    assert!(!d.is_open(&sha, &commands));
    d.open(&sha, tiny_image(), commands.clone());
    assert!(d.is_open(&sha, &commands));
    assert!(
        d.cached(&sha, at).is_none(),
        "other commands, another cache"
    );
    let noreturn = d.decompile(&sha, at).unwrap_or_else(|e| panic!("{e}"));
    assert!(noreturn.c.contains("does not return"), "{}", noreturn.c);

    let (mut d, sha) = open_tiny(&["option readonly on", "option bogus"]);
    match d.decompile(&sha, at) {
        Err(Failure::Refused { command, output }) => {
            assert_eq!("option bogus", command);
            assert!(output.contains("Bad option"), "{output}");
        }
        other => panic!("{other:?}"),
    }
}

/// A function's comments wait until it is read: the image loads without loading any function to
/// comment it, each function read is told its own once, and its C shows them as when they came
/// with the load. The control: with the comments sent at the load (`set_defer_comments(false)`),
/// every commented function is loaded before the first is read, and the C is the same.
#[test]
fn a_functions_comments_are_sent_when_it_is_read() {
    let (two, three) = (tiny_export("fnTwoArgs"), tiny_export("fnThreeArgs"));
    let commands: Vec<String> = [
        "option readonly on".to_string(),
        atlas_decomp::decomp::COMMENTS_OPEN.into(),
        "lo fu fnTwoArgs".into(),
        format!("comment instruction r{two:#x} prototype: two's own"),
        "lo fu fnThreeArgs".into(),
        format!("comment instruction r{three:#x} prototype: three's own"),
        format!("comment instruction r{three:#x} values: three's enum"),
        atlas_decomp::decomp::COMMENTS_CLOSE.into(),
    ]
    .into();
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let read = |defer: bool| {
        let trace = dir.join(format!("trace-{defer}"));
        let _ = std::fs::remove_file(&trace);
        let mut g = ghidra();
        g.trace = Some(trace.clone());
        let mut d = Decompiler::new(g);
        d.set_defer_comments(defer);
        let sha = sha256(tiny());
        d.open(&sha, tiny_image(), commands.clone());
        let c: Vec<String> = [two, three, two]
            .iter()
            .map(|at| {
                d.decompile(&sha, *at)
                    .unwrap_or_else(|e| panic!("{e}"))
                    .c
                    .clone()
            })
            .collect();
        let sent: Vec<String> = std::fs::read_to_string(&trace)
            .expect("the trace")
            .lines()
            .filter(|l| !l.starts_with("#>"))
            .map(str::to_string)
            .collect();
        (c, sent)
    };
    let before = |sent: &[String], what: &str| {
        let first = sent
            .iter()
            .position(|c| c == "decompile")
            .expect("a decompile");
        sent[..first].iter().filter(|c| c.contains(what)).count()
    };
    let (c, sent) = read(true);
    assert!(c[0].contains("prototype: two's own"), "{}", c[0]);
    assert!(!c[0].contains("three's"), "{}", c[0]);
    assert!(c[1].contains("prototype: three's own"), "{}", c[1]);
    assert!(c[1].contains("values: three's enum"), "{}", c[1]);
    assert_eq!(c[0], c[2]);
    assert_eq!(0, before(&sent, "fnThreeArgs"), "{sent:#?}");
    let told = |what: &str| sent.iter().filter(|c| c.contains(what)).count();
    assert_eq!(
        (1, 1, 1),
        (told("two's own"), told("three's own"), told("three's enum"))
    );
    assert_eq!(2, told(atlas_decomp::decomp::COMMENTS_OPEN), "{sent:#?}");

    let (eager, sent) = read(false);
    assert_eq!(c, eager, "the same C either way");
    assert_eq!(1, before(&sent, "fnThreeArgs"), "{sent:#?}");
    assert_eq!(1, sent.iter().filter(|c| c.contains("three's own")).count());
    let _ = std::fs::remove_dir_all(&dir);
}

const MERGED: &str = "sceTinyMergedValues";

/// tiny.c built with sceTinyMergedValues (ps4-abi ABI-156): one register holds a call's result and then an
/// SCE error code, which decomp merges into one variable.
fn merged() -> &'static (Vec<u8>, BinaryImage, u64) {
    static BUILT: OnceLock<(Vec<u8>, BinaryImage, u64)> = OnceLock::new();
    BUILT.get_or_init(|| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let flags = [
            "-DTINY_MERGED_VALUES",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ];
        let module = atlas_testkit::sce::build_exporting(&dir, &flags, &[MERGED])
            .unwrap_or_else(|e| panic!("{e}"));
        let raw = std::fs::read(module).expect("tiny.oelf");
        let _ = std::fs::remove_dir_all(dir);
        let naming = Naming {
            names: atlas_testkit::sce::EXPORTS
                .iter()
                .chain(&[MERGED])
                .map(|n| (nid(n), n.to_string()))
                .collect(),
            ..Default::default()
        };
        let image = binary_image(&Image::read(raw.clone()).expect("its image"), &naming);
        let nid = nid(MERGED);
        let at = atlas_image::sce::SceImage::parse(&raw)
            .expect("an SCE image")
            .exports
            .iter()
            .find(|e| e.nid == nid && e.is_function)
            .expect("exported")
            .address;
        (raw, image, at)
    })
}

/// sceTinyMergedValues read with a person's `renames`.
fn read_merged(renames: Vec<Rename>) -> Arc<atlas_decomp::decomp::Decompiled> {
    let (raw, image, at) = merged();
    let mut d = Decompiler::new(ghidra());
    let annotated = Annotated {
        renames: BTreeMap::from([(*at, renames)]),
        laid: Vec::new(),
    };
    let sha = sha256(raw);
    d.open_annotated(&sha, image.clone(), Vec::new(), BTreeSet::new(), annotated);
    d.decompile(&sha, *at).unwrap_or_else(|e| panic!("{e}"))
}

fn line_with<'a>(c: &'a str, what: &str) -> &'a str {
    c.lines()
        .find(|l| l.contains(what))
        .unwrap_or_else(|| panic!("no line with {what:?}:\n{c}"))
}

fn rename(storage: Storage, name: &str, ty: Option<&str>) -> Rename {
    Rename {
        storage,
        name: name.into(),
        ty: ty.map(str::to_string),
        array: None,
    }
}

/// Splitting the rounded result invalidates the divisor's generated symbol. Apply
/// the map-based divisor name before that split, regardless of request order.
#[test]
fn sign_extended_global_divisor_name_reaches_c_with_omission_control() {
    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    let name = "sceTinyLocalDivisor";
    let module = atlas_testkit::sce::build_exporting(
        &dir,
        &[
            "-DTINY_LOCAL_DIVISOR",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &[name],
    )
    .unwrap();
    let raw = std::fs::read(module).unwrap();
    let image = Image::read(raw.clone()).unwrap();
    let at = atlas_image::sce::SceImage::parse(&raw)
        .unwrap()
        .exports
        .iter()
        .find(|e| e.nid == nid(name))
        .unwrap()
        .address;
    let load = image
        .decode(at, 128)
        .unwrap()
        .into_iter()
        .find(|i| i.mnemonic() == iced_x86::Mnemonic::Movsxd)
        .unwrap()
        .ip();
    let storage = Storage::Register {
        register: Register::named("R11").unwrap(),
        at: load,
    };
    let sha = sha256(&raw);
    let read = |renames| {
        let mut d = Decompiler::new(ghidra());
        d.open_annotated(
            &sha,
            binary_image(&image, &Naming::default()),
            vec![],
            BTreeSet::new(),
            Annotated {
                renames: BTreeMap::from([(at, renames)]),
                laid: vec![],
            },
        );
        d.decompile(&sha, at).unwrap()
    };
    let plain = read(vec![]);
    let rounded = plain
        .values
        .iter()
        .find_map(|v| {
            let s @ Storage::Register { register, .. } = v.storage? else {
                return None;
            };
            (register == Register::named("RSI").unwrap()).then_some(s)
        })
        .unwrap();
    let named = read(vec![
        rename(rounded, "rounded_size", Some("uint8")),
        rename(storage, "block_size", Some("uint8")),
    ]);
    assert!(
        named.renamed.contains("block_size"),
        "{}\n{:?}\n{:?}",
        named.c,
        named.locals,
        named.unapplied
    );
    assert!(named
        .tokens
        .iter()
        .any(|t| t.text == "block_size" && t.varref.is_some()));
    assert!(named.renamed.contains("rounded_size"), "{}", named.c);
    assert!(named.retyped.contains("block_size"));
    assert!(named.unapplied.is_empty(), "{:?}", named.unapplied);
    assert!(named
        .locals
        .iter()
        .any(|e| e.name == "block_size" && e.storage == Some(storage)));
    // Omit only the divisor choice; the same split still applies and the same
    // register key remains mapped to a generated name used in the C.
    let omitted = read(vec![rename(rounded, "rounded_size", Some("uint8"))]);
    let generated = omitted
        .locals
        .iter()
        .find(|e| e.storage == Some(storage))
        .unwrap();
    assert!(generated.name.starts_with("uVar"), "{generated:?}");
    assert!(omitted
        .tokens
        .iter()
        .any(|t| t.text == generated.name && t.varref.is_some()));
    assert!(!omitted.c.contains("block_size"));
    assert!(omitted.renamed.contains("rounded_size"));
    // The divisor alone was always nameable, including its sign-extended load.
    let alone = read(vec![rename(storage, "block_size", Some("uint8"))]);
    assert!(alone.renamed.contains("block_size"));
}

/// ps4-abi ABI-156 criterion 1. The control: with no name, decomp merges the call's result and the error
/// code into one variable, and lists its two values, each keyed by RAX and its usepoint. A name
/// for the whole variable is renamed and isolated, so it no longer spreads onto the error code;
/// a name for the second value alone splits it out by `type varnode`; both, with a type.
#[test]
fn a_name_for_one_value_of_a_merged_variable_splits_it_out() {
    let plain = read_merged(Vec::new());
    let variable = line_with(&plain.c, "-0x7ffe0000")
        .split_whitespace()
        .next()
        .expect("an assignment")
        .to_string();
    assert!(
        line_with(&plain.c, "();").contains(&format!("{variable} = ")),
        "one variable holds both values:\n{}",
        plain.c
    );
    let values: Vec<_> = plain
        .values
        .iter()
        .filter(|v| v.variable == variable)
        .collect();
    assert_eq!(2, values.len(), "{:?}", plain.values);
    let key = |i: usize| values[i].storage.expect("a register holds it");
    let entry = plain
        .locals
        .iter()
        .find(|e| e.name == variable)
        .and_then(|e| e.storage);
    assert_eq!(
        Some(key(0)),
        entry,
        "the first value is the one print map keys"
    );
    let rax = Register::named("RAX").expect("RAX");
    assert!(matches!(key(1), Storage::Register { register, .. } if register == rax));
    assert_ne!(key(0), key(1));
    assert_eq!(Some(("EAX".to_string(), 4)), values[1].register);
    // Each use of the variable in the C names the value it prints.
    let uses: Vec<u64> = plain
        .tokens
        .iter()
        .filter(|t| t.text == variable)
        .filter_map(|t| t.varref)
        .collect();
    assert!(uses.len() >= 4, "{uses:?}");
    for (i, v) in values.iter().enumerate() {
        assert!(
            uses.iter().any(|r| v.varrefs.contains(r)),
            "value {i} is printed"
        );
    }

    // The whole variable named: the name stays on the call's result.
    let whole = read_merged(vec![rename(key(0), "rc", None)]);
    assert!(line_with(&whole.c, "();").contains("rc = "), "{}", whole.c);
    assert!(
        !line_with(&whole.c, "-0x7ffe0000").contains("rc"),
        "{}",
        whole.c
    );
    assert_eq!(
        (BTreeSet::from(["rc".to_string()]), Vec::<String>::new()),
        (whole.renamed.clone(), whole.unapplied.clone())
    );

    // The second value alone: split out, the first left to decomp.
    let value = read_merged(vec![rename(key(1), "err", None)]);
    assert!(
        line_with(&value.c, "-0x7ffe0000").contains("err = "),
        "{}",
        value.c
    );
    assert!(
        line_with(&value.c, "();").contains(&format!("{variable} = ")),
        "{}",
        value.c
    );
    assert!(
        value.values.is_empty(),
        "nothing is merged: {:?}",
        value.values
    );
    assert_eq!(
        (BTreeSet::from(["err".to_string()]), Vec::<String>::new()),
        (value.renamed.clone(), value.unapplied.clone())
    );

    // Both, the second typed.
    let both = read_merged(vec![
        rename(key(0), "rc", None),
        rename(key(1), "err", Some("uint4")),
    ]);
    assert!(line_with(&both.c, "();").contains("rc = "), "{}", both.c);
    assert!(both.c.contains("uint4 err;"), "{}", both.c);
    assert!(both.c.contains("err = *"), "{}", both.c);
    assert_eq!(
        (BTreeSet::from(["err".to_string()]), Vec::<String>::new()),
        (both.retyped.clone(), both.unapplied.clone())
    );
}

/// ps4-abi ABI-156 criterion 2: a name keyed to an instruction that writes the value but is no usepoint
/// print high lists (0x162f6 in sceKernelRename; here the op defining the join) is not sent, and
/// is reported, never silent. The control: at the usepoint print high lists, the same name splits.
#[test]
fn a_split_at_no_usepoint_is_reported() {
    let plain = read_merged(Vec::new());
    let second = plain
        .values
        .iter()
        .find(|v| plain.locals.iter().all(|e| e.storage != v.storage))
        .expect("a value print map does not key");
    let Some(Storage::Register { register, at }) = second.storage else {
        panic!("{second:?}");
    };
    let write = *second
        .writes
        .iter()
        .find(|w| **w != at)
        .expect("a write that is not the usepoint");
    let planted = Storage::Register {
        register,
        at: write,
    };
    let d = read_merged(vec![rename(planted, "err", None)]);
    assert!(d.renamed.is_empty(), "{:?}", d.renamed);
    assert!(
        d.tokens.iter().all(|t| t.text != "err"),
        "nothing was sent:\n{}",
        d.c
    );
    assert_eq!(1, d.unapplied.len(), "{:?}", d.unapplied);
    let said = &d.unapplied[0];
    assert!(
        said.contains(&format!("print high lists no value in {planted}")),
        "{said}"
    );
    assert!(said.contains(&format!("RAX from {at:#x}")), "{said}");
    // The control.
    let taken = read_merged(vec![rename(
        Storage::Register { register, at },
        "err",
        None,
    )]);
    assert!(taken.unapplied.is_empty(), "{:?}", taken.unapplied);
    assert!(taken.renamed.contains("err"));
}

/// The C's tokens split into its lines, each line's tokens' instruction addresses.
fn line_addresses(f: &atlas_decomp::decomp::Decompiled) -> Vec<(String, BTreeSet<u64>)> {
    let mut lines = vec![(String::new(), BTreeSet::new())];
    for t in &f.tokens {
        if t.kind == TokenKind::Break {
            lines.push((String::new(), BTreeSet::new()));
            continue;
        }
        if let Some(last) = lines.last_mut() {
            last.0.push_str(&t.text);
            last.1.extend(t.address);
        }
    }
    lines
}

/// ATL-5.8: each line of the C carries the addresses of the instructions it prints, from decomp's
/// own op references (`opref`, looked up in `print raw`). sceTinyPassesSecond's call line carries
/// the `call` instruction the image holds, and only it; every address any line carries is an
/// instruction of the function. The controls: the declarations and braces carry none, the return
/// line does not carry the call, and another function's lines carry none of its addresses.
#[test]
fn each_line_of_the_c_carries_the_addresses_of_its_instructions() {
    let (mut d, sha) = open_tiny(&[]);
    let at = tiny_export("sceTinyPassesSecond");
    let f = d.decompile(&sha, at).unwrap_or_else(|e| panic!("{e}"));
    let image = Image::read(tiny().clone()).expect("tiny's image");
    let insns = image.decode(at, 64).expect("its instructions");
    let starts: BTreeSet<u64> = insns.iter().map(|i| i.ip()).collect();
    let callee = tiny_export("sceTinyTakesPath");
    let calls: BTreeSet<u64> = insns
        .iter()
        .filter(|i| i.is_call_near() && i.near_branch_target() == callee)
        .map(|i| i.ip())
        .collect();
    assert_eq!(1, calls.len(), "one call of sceTinyTakesPath: {calls:?}");

    let lines = line_addresses(&f);
    let call_line = lines
        .iter()
        .find(|(text, _)| text.contains("sceTinyTakesPath("))
        .unwrap_or_else(|| panic!("no call line:\n{}", f.c));
    assert_eq!(calls, call_line.1, "{}", call_line.0);
    let returns = lines
        .iter()
        .find(|(text, _)| text.trim_start().starts_with("return"))
        .unwrap_or_else(|| panic!("no return line:\n{}", f.c));
    assert!(!returns.1.is_empty(), "{}", returns.0);
    assert!(returns.1.is_disjoint(&calls), "{returns:?}");
    for (text, addresses) in &lines {
        assert!(addresses.is_subset(&starts), "{text}: {addresses:x?}");
        // A brace, a blank line and a local's declaration (`int4 iVar1;`) print no op.
        let t = text.trim();
        if matches!(t, "" | "{" | "}") || t.starts_with("int4 ") && !t.contains('(') {
            assert!(addresses.is_empty(), "{text:?} carries {addresses:x?}");
        }
    }
    // The prototype line prints no op.
    assert!(lines
        .iter()
        .find(|(text, _)| text.contains("sceTinyPassesSecond("))
        .is_some_and(|(_, a)| a.is_empty()));

    let other = d
        .decompile(&sha, tiny_export("sceTinyLogs"))
        .unwrap_or_else(|e| panic!("{e}"));
    let theirs: BTreeSet<u64> = line_addresses(&other)
        .into_iter()
        .flat_map(|(_, a)| a)
        .collect();
    assert!(!theirs.is_empty());
    assert!(theirs.is_disjoint(&starts), "{theirs:x?}");
}
