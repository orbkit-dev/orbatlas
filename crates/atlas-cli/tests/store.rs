// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.11 on the owner's store: atlas-cli's `measure` gives the reference's (orbdata's)
//! measured/ps4/libSceRandom/ byte for byte, file by file, and `store verify` and `list` read the store as
//! ps4-abi's did. The store is read only. ATL-11 (ATL-5.7's parity, which was atlas-measure's
//! tests/parity.rs): `measure --all --check`, in the project the reference commits, finds every
//! file of its measured/ what the store gives, but for two planted differences. With a warm sweep
//! cache (`$ORBATLAS_SWEEP_CACHE`, default `~/.cache/ps4-abi-sweep`, keyed by the digest of what the
//! sweep reaches) that takes under a minute in release; cold, over an hour. decision-22: the project
//! is orbdata's HEAD, and every file of HEAD's measured/ is held to this orbatlas's digest of its kind
//! here too (no store read, decision-26), since both go red after a change of the measuring code
//! until orbdata is regenerated.
//!
//! ⚠ Ignored by `cargo test`: they read the store. `cargo xtask store-tests` runs them with
//! `$ORBATLAS_STORE` set; without it they fail, never skip.

#[path = "../../orbatlas/tests/support/mod.rs"]
mod support;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CALLERS_NAME: &str = "system modules, /system/common/lib, firmware 11.00";

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
        .args(args)
        .env("ORBATLAS_STORE", support::store())
        .output()
        .expect("the binary runs")
}

#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn measure_gives_the_references_measured_file_from_the_store() {
    let lib = support::store().join("ps4/firmware/11.00/system/common/lib");
    let image = lib.join("libSceRandom.sprx");
    let (image, lib) = (image.to_str().unwrap(), lib.to_str().unwrap());
    let base = [
        "measure",
        "--image",
        image,
        "--library",
        "libSceRandom",
        "--out",
    ];
    let s = support::Scratch::new("measure-one");
    let (with, without) = (s.join("with"), s.join("without"));
    let mut args = base.to_vec();
    args.extend([
        with.to_str().unwrap(),
        "--callers",
        lib,
        "--callers-name",
        CALLERS_NAME,
    ]);
    let o = cli(&args);
    assert_eq!(
        Some(0),
        o.status.code(),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    // decision-26: each kind's file, byte for byte the reference's.
    let kinds = ["core", "gates", "globals", "structures", "values"];
    let differing = |dir: &Path| -> Vec<&str> {
        kinds
            .iter()
            .copied()
            .filter(|k| {
                std::fs::read_to_string(dir.join(format!("{k}.json"))).ok()
                    != Some(support::committed(&format!(
                        "measured/ps4/libSceRandom/{k}.json"
                    )))
            })
            .collect()
    };
    assert_eq!(
        differing(&with),
        Vec::<&str>::new(),
        "measured/ps4/libSceRandom/ is not the reference's"
    );
    // The control: without the system modules as callers there are no ceilings, and core.json is
    // not the reference's.
    let mut args = base.to_vec();
    args.push(without.to_str().unwrap());
    let o = cli(&args);
    assert_eq!(Some(0), o.status.code());
    assert!(differing(&without).contains(&"core"));
}

#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn store_verify_and_list_read_the_owners_store() {
    let o = cli(&["store", "verify"]);
    let said = String::from_utf8_lossy(&o.stdout);
    assert_eq!(
        Some(0),
        o.status.code(),
        "{said}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(said.contains("each what MANIFEST.tsv records"), "{said}");
    let o = cli(&["store", "list"]);
    let said = String::from_utf8_lossy(&o.stdout);
    assert_eq!(Some(0), o.status.code());
    for group in ["ps4/firmware/11.00\t", "ps4/callers/npxs\t", "hardware\t"] {
        assert!(said.contains(group), "{group}: {said}");
    }
    // The control: a directory that is not a store is refused.
    let o = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
        .args(["store", "verify"])
        .env("ORBATLAS_STORE", support::store().join("ps4"))
        .output()
        .expect("the binary runs");
    assert_eq!(Some(1), o.status.code());
}

/// What is wrong with the project at `dir` for this orbatlas's measuring digest (`digest`, every
/// kind's together): its orbatlas.toml naming another, and each file of a library's or a corpus's
/// directory under measured/ whose digest is not this orbatlas's of its kind (decision-26).
fn not_at_the_digest(dir: &Path, digest: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    let file = std::fs::read_to_string(dir.join("orbatlas.toml")).expect("orbatlas.toml");
    if !file.contains(&format!("measuring_digest = \"{digest}\"")) {
        wrong.push("orbatlas.toml: another measuring digest".to_string());
    }
    let measured = dir.join("measured");
    wrong.extend(atlas_app::commands::in_project::stale_files(&measured));
    let libraries = std::fs::read_dir(measured.join("ps4"))
        .expect("measured/ps4/")
        .flatten()
        .filter(|e| e.path().join("core.json").is_file())
        .count();
    if libraries < 20 {
        wrong.push(format!("{libraries} measured librarie(s)"));
    }
    wrong
}

/// decision-22, decision-26: on orbdata's HEAD, every file of measured/ is at this orbatlas's digest
/// of its kind, and its project file names them together. ⚠ Red on purpose after a change of the
/// measuring code, until orbdata's measured/ is regenerated (`atlas-cli measure --all`, which makes
/// the stale kinds' files again): so it runs with the store tests, beside `measure --all --check`,
/// and `cargo xtask test` stays green on main meanwhile. It reads no store. The control, a planted
/// broken copy of HEAD's project: one file at another digest, and orbatlas.toml naming another, are
/// each refused.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn heads_measured_is_at_this_orbatlass_measuring_digest() {
    let digest = atlas_app::commands::project::running().measuring_digest;
    assert_eq!(
        not_at_the_digest(support::project(), &digest),
        Vec::<String>::new()
    );
    let s = support::Scratch::project("digest-control");
    let file = s.join("measured/ps4/libSceRandom/values.json");
    let text = std::fs::read_to_string(&file).expect("measured/ps4/libSceRandom/values.json");
    let planted = zeroed_digest(&text);
    assert_ne!(planted, text, "the plant took");
    std::fs::write(&file, planted).expect("planted");
    let toml = s.join("orbatlas.toml");
    let text = std::fs::read_to_string(&toml).expect("orbatlas.toml");
    std::fs::write(&toml, text.replace(&digest, &"0".repeat(64))).expect("planted");
    let wrong = not_at_the_digest(&s.0, &digest);
    assert_eq!(wrong.len(), 2, "{wrong:#?}");
    assert!(wrong[0].starts_with("orbatlas.toml"), "{wrong:#?}");
    assert_eq!(wrong[1], "ps4/libSceRandom/values.json", "{wrong:#?}");
}

/// `text`, a kind's file, with the digest it records made zeros.
fn zeroed_digest(text: &str) -> String {
    let at = text.find("\n  \"digest\": \"").expect("a digest") + "\n  \"digest\": \"".len();
    format!("{}{}{}", &text[..at], "0".repeat(64), &text[at + 64..])
}

/// Every file below `dir` with its bytes, relative.
fn tree(dir: &Path, root: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    for entry in std::fs::read_dir(dir).expect("a directory").flatten() {
        let path = entry.path();
        if path.is_dir() {
            tree(&path, root, out);
        } else {
            let rel = path
                .strip_prefix(root)
                .expect("below")
                .display()
                .to_string();
            out.push((rel, std::fs::read(&path).expect("read")));
        }
    }
}

#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn measure_all_finds_the_references_measured_what_the_store_gives() {
    let s = support::Scratch::project("measure-all");
    // The project file names what the store must hold for every file of measured/.
    let text = std::fs::read_to_string(s.join("orbatlas.toml")).expect("orbatlas.toml");
    assert!(text.contains("\"ps4/callers/npxs\""), "{text}");
    let measured = s.join("measured");
    let mut committed = Vec::new();
    tree(&measured, &measured, &mut committed);
    // The controls, planted: a byte of one file changed, a file nothing gives, and a file whose
    // digest is not this orbatlas's (decision-26). Every other file must be what the store gives.
    let changed = measured.join("ps4/callers/npxs/libSceRandom/core.json");
    let text = std::fs::read_to_string(&changed).expect("read");
    let planted = text.replacen("\"functions\"", "\"function\"", 1);
    assert_ne!(planted, text);
    std::fs::write(&changed, planted).expect("planted");
    std::fs::write(measured.join("ps4/hardware/planted.json"), "{}").expect("planted");
    let stale = measured.join("ps4/libSceRandom/globals.json");
    let text = std::fs::read_to_string(&stale).expect("read");
    std::fs::write(&stale, zeroed_digest(&text)).expect("planted");
    let mut before = Vec::new();
    tree(&measured, &measured, &mut before);

    let o = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
        .args(["measure", "--all", "--check"])
        .current_dir(&s.0)
        .env("ORBATLAS_STORE", support::store())
        .output()
        .expect("the binary runs");
    let err = String::from_utf8_lossy(&o.stderr);
    let said: Vec<&str> = err
        .lines()
        .filter(|l| l.starts_with('/') || l.starts_with("FAILED") || l.starts_with("Error"))
        .collect();
    assert_eq!(Some(1), o.status.code(), "{said:?}");
    assert_eq!(3, said.len(), "{said:#?}");
    assert!(
        said.iter().any(|l| l.ends_with(
            "measured/ps4/callers/npxs/libSceRandom/core.json: not what its inputs give now"
        )),
        "{said:#?}"
    );
    assert!(
        said.iter().any(|l| l.ends_with(
            "measured/ps4/hardware/planted.json: nothing measure --all regenerates gives this file"
        )),
        "{said:#?}"
    );
    assert!(
        said.iter().any(|l| l.contains("measured/ps4/libSceRandom/globals.json: stale: made at \
                                       digest 0000000000000000000000000000000000000000000000000000000000000000")),
        "{said:#?}"
    );
    assert!(err.contains("3 difference(s) or failure(s)"), "{err}");
    // --check wrote nothing.
    let mut after = Vec::new();
    tree(&measured, &measured, &mut after);
    assert!(before == after, "--check changed measured/");
    // More files than the planted two were compared: every library, corpus and run.
    assert!(committed.len() > 80, "{} file(s)", committed.len());
}

/// atlas-cli run in `dir`, no store named.
fn cli_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
        .args(args)
        .current_dir(dir)
        .env_remove("ORBATLAS_STORE")
        .output()
        .expect("the binary runs")
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// Every file of `dir` directly in it (not below), sorted.
fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    out.sort();
    out
}

/// `ingest-klog`, `external-freebsd-man`, `external-ps5rs` and `external-ps4libdoc` (ATL-7.9): over the project HEAD
/// commits, each `--check` passes against HEAD's files (they are what the code gives from the
/// pinned inputs and HEAD's hardware/), and writing gives those files. decision-22: a check that HEAD reproduces goes red after a change
/// of the code that writes it until orbdata is regenerated, so it is a store test, though it reads
/// no store. The controls: a file changed
/// by a byte, and a planted file, are stale.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn ingest_klog_and_the_external_commands_reproduce_the_references_files() {
    let s = support::Scratch::project("external");
    for (dir, line) in [
        ("measured/ps4/hardware", &["ingest-klog", "--check"][..]),
        ("external/freebsd-man", &["external-freebsd-man", "--check"]),
        ("external/ps5rs", &["external-ps5rs", "--check"]),
    ] {
        let o = cli_in(&s.0, line);
        assert_eq!(Some(0), o.status.code(), "{line:?}: {}", err(&o));
        let path = files_in(&s.join(dir))
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("{dir}: no file at HEAD"));
        let text = std::fs::read_to_string(&path).expect("read");
        std::fs::write(&path, format!("{text} ")).expect("changed");
        let o = cli_in(&s.0, line);
        assert_eq!(Some(1), o.status.code(), "{line:?}, changed: {}", err(&o));
        std::fs::write(&path, text).expect("restored");
        let planted = s.join(dir).join("planted.json");
        std::fs::write(&planted, "{}").expect("planted");
        let o = cli_in(&s.0, line);
        assert_eq!(Some(1), o.status.code(), "{line:?}, planted: {}", err(&o));
        std::fs::remove_file(&planted).expect("removed");
    }
    // Written, ingest-klog gives the files back unchanged.
    let hardware: Vec<PathBuf> = files_in(&s.join("measured/ps4/hardware"))
        .into_iter()
        .filter(|f| f.extension().is_some_and(|e| e == "json"))
        .collect();
    let before: Vec<Vec<u8>> = hardware
        .iter()
        .map(|f| std::fs::read(f).expect("read"))
        .collect();
    let o = cli_in(&s.0, &["ingest-klog"]);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    let after: Vec<Vec<u8>> = hardware
        .iter()
        .map(|f| std::fs::read(f).expect("read"))
        .collect();
    assert!(
        before == after,
        "ingest-klog changed measured/ps4/hardware/"
    );
    for f in &hardware {
        let text = std::fs::read_to_string(f).expect("read");
        assert!(
            text.contains("Generated by `atlas-cli ingest-klog`"),
            "{}",
            f.display()
        );
    }

    // external-ps4libdoc from the pinned clone, into a directory of its own.
    let out = s.join("ps4libdoc");
    let o = cli_in(
        &s.0,
        &["external-ps4libdoc", "--out", out.to_str().unwrap()],
    );
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    let readme = std::fs::read_to_string(out.join("README.md")).expect("README.md");
    let theirs =
        std::fs::read_to_string(s.join("external/ps4libdoc/README.md")).expect("README.md");
    assert_eq!(readme, theirs);
    let o = cli_in(
        &s.0,
        &[
            "external-ps4libdoc",
            "--out",
            out.to_str().unwrap(),
            "--check",
        ],
    );
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    std::fs::write(out.join("README.md"), format!("{theirs} ")).expect("changed");
    let o = cli_in(
        &s.0,
        &[
            "external-ps4libdoc",
            "--out",
            out.to_str().unwrap(),
            "--check",
        ],
    );
    assert_eq!(Some(1), o.status.code(), "{}", err(&o));
    assert!(err(&o).contains("README.md: not what the transposition writes now"));
}

/// ATL-66.3 on the owner's store (read only): the reference's project with `ps5/firmware/7.00` added
/// to store.needs measures PS5's libkernel and a few PS5 libraries with `measure --library
/// --platform ps5` into its scratch copy's measured/ps5/, each with `image.platform` "ps5" at 7.00,
/// valid, and no fact of FreeBSD's table (decision-20); PS4's committed files are untouched. Prints
/// the arity coverage of PS5's libkernel beside PS4's on the NIDs both export, and each library's
/// time. The control: PS5's libkernel image measured as PS4's (`--platform ps4`) is refused.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn ps5_libraries_measure_from_the_store_into_measured_ps5() {
    let s = support::Scratch::project("measure-ps5");
    let toml = s.join("orbatlas.toml");
    let text = std::fs::read_to_string(&toml).expect("orbatlas.toml");
    // The reference may need PS5's dump already; where it does not, it is added.
    if !text.contains("\"ps5/firmware/7.00\"") {
        let added = text.replacen(
            "needs = [\"ps4/firmware/11.00\"",
            "needs = [\"ps4/firmware/11.00\", \"ps5/firmware/7.00\"",
            1,
        );
        assert_ne!(added, text, "{text}");
        std::fs::write(&toml, added).expect("written");
    }
    let mut ps4_before = Vec::new();
    tree(&s.join("measured"), &s.join("measured"), &mut ps4_before);
    // A library's directory, its files assembled (decision-26).
    let read = |rel: &str| -> serde_json::Value {
        atlas_app::commands::in_project::read_measured(&s.join(rel)).expect("assembles")
    };
    for library in [
        "libkernel",
        "libSceAudioOut",
        "libScePad",
        "libSceUserService",
        "libSceSysmodule",
    ] {
        let t = std::time::Instant::now();
        let o = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
            .args(["measure", "--library", library, "--platform", "ps5"])
            .current_dir(&s.0)
            .env("ORBATLAS_STORE", support::store())
            .output()
            .expect("the binary runs");
        assert_eq!(Some(0), o.status.code(), "{library}: {}", err(&o));
        let doc = read(&format!("measured/ps5/{library}"));
        assert_eq!(doc["image"]["platform"], "ps5", "{library}");
        assert_eq!(doc["image"]["firmware"], "7.00", "{library}");
        let file = s.join(format!("measured/ps5/{library}"));
        let v = cli(&["validate", "--measured", file.to_str().expect("UTF-8")]);
        assert_eq!(Some(0), v.status.code(), "{library}: {}", err(&v));
        let functions = doc["functions"].as_object().expect("functions");
        assert!(
            functions
                .values()
                .all(|f| f["arity"]["floor"].get("kernel_table").is_none()
                    && f.get("wrapper").is_none()),
            "{library}: a fact of FreeBSD's table"
        );
        println!(
            "{library}: {} function(s) in {:.1?}",
            functions.len(),
            t.elapsed()
        );
    }
    let mut ps4_after = Vec::new();
    tree(&s.join("measured"), &s.join("measured"), &mut ps4_after);
    ps4_before.retain(|(rel, _)| !rel.starts_with("ps5/"));
    ps4_after.retain(|(rel, _)| !rel.starts_with("ps5/"));
    assert!(ps4_before == ps4_after, "PS4's measured/ changed");

    // PS5's libkernel beside PS4's, on the NIDs both export.
    let (four, five) = (
        read("measured/ps4/libkernel"),
        read("measured/ps5/libkernel"),
    );
    let (f4, f5) = (
        four["functions"].as_object().expect("PS4's"),
        five["functions"].as_object().expect("PS5's"),
    );
    let both: Vec<&String> = f4.keys().filter(|n| f5.contains_key(*n)).collect();
    let value = |f: &serde_json::Value, k: &str| f["arity"][k]["value"].as_u64();
    let count = |p: &dyn Fn(&serde_json::Value, &serde_json::Value) -> bool| {
        both.iter().filter(|n| p(&f4[**n], &f5[**n])).count()
    };
    println!(
        "libkernel: PS4 {} function(s), PS5 {}, both {}",
        f4.len(),
        f5.len(),
        both.len()
    );
    println!(
        "  floors: PS4 {}, PS5 {}, equal {}, PS5 lower {}, PS5 higher {}; PS4's resting on \
         FreeBSD's table {}; PS5's kernel arity not established {}",
        count(&|a, _| value(a, "floor").is_some()),
        count(&|_, b| value(b, "floor").is_some()),
        count(&|a, b| value(a, "floor").is_some() && value(a, "floor") == value(b, "floor")),
        count(
            &|a, b| matches!((value(a, "floor"), value(b, "floor")), (Some(x), Some(y)) if y < x)
        ),
        count(
            &|a, b| matches!((value(a, "floor"), value(b, "floor")), (Some(x), Some(y)) if y > x)
        ),
        count(&|a, _| a["arity"]["floor"].get("kernel_table").is_some()),
        count(&|_, b| b["not_established"].get("kernel_arity").is_some()),
    );
    println!(
        "  ceilings: PS4 {}, PS5 {}, equal {}; exact (floor = ceiling): PS4 {}, PS5 {}",
        count(&|a, _| value(a, "ceiling").is_some()),
        count(&|_, b| value(b, "ceiling").is_some()),
        count(&|a, b| value(a, "ceiling").is_some() && value(a, "ceiling") == value(b, "ceiling")),
        count(&|a, _| value(a, "floor").is_some() && value(a, "floor") == value(a, "ceiling")),
        count(&|_, b| value(b, "floor").is_some() && value(b, "floor") == value(b, "ceiling")),
    );
    assert!(both.len() > 1000, "{} NID(s) on both", both.len());

    // The control: PS5's image filed as PS4's is refused, never measured with PS4's loader.
    let image = support::store().join("ps5/firmware/7.00/system/common/lib/libkernel.sprx");
    let o = cli(&[
        "measure",
        "--image",
        image.to_str().expect("UTF-8"),
        "--library",
        "libkernel",
        "--platform",
        "ps4",
        "--stdout",
    ]);
    assert_eq!(Some(1), o.status.code(), "{}", err(&o));
    assert!(
        err(&o).contains("laid out for ps5, measured here as ps4's"),
        "{}",
        err(&o)
    );
}
