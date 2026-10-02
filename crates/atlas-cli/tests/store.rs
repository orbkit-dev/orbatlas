// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.11 on the owner's store: atlas-cli's `measure` gives the reference's (orbdata's)
//! measured/libSceRandom.json byte for byte, and `store verify` and `list` read the store as
//! ps4-abi's did. The store is read only. ATL-11 (ATL-5.7's parity, which was atlas-measure's
//! tests/parity.rs): `measure --all --check`, in the project the reference commits, finds every
//! file of its measured/ what the store gives, but for two planted differences. With a warm sweep
//! cache (`$ORBATLAS_SWEEP_CACHE`, default `~/.cache/ps4-abi-sweep`, keyed by the measuring digest)
//! that takes half a minute in release; cold, about 45 minutes.
//!
//! ⚠ Ignored by `cargo test`: they read the store. `cargo xtask store-tests` runs them with
//! `$ORBATLAS_STORE` set; without it they fail, never skip.

#[path = "../../orbatlas/tests/support/mod.rs"]
mod support;

use std::path::Path;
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
        "--stdout",
    ];
    let mut args = base.to_vec();
    args.extend(["--callers", lib, "--callers-name", CALLERS_NAME]);
    let o = cli(&args);
    assert_eq!(
        Some(0),
        o.status.code(),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let ours = String::from_utf8(o.stdout).expect("UTF-8");
    let theirs = support::committed("measured/libSceRandom.json");
    assert!(
        ours == theirs,
        "measured/libSceRandom.json is not the reference's"
    );
    // The control: without the system modules as callers there are no ceilings, and the file is
    // not the reference's.
    let o = cli(&base);
    assert_eq!(Some(0), o.status.code());
    assert!(String::from_utf8_lossy(&o.stdout) != theirs);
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
    // The controls, planted: a byte of one file changed, and a file nothing
    // gives. Every other file must be what the store gives.
    let changed = measured.join("callers/npxs/libSceRandom.json");
    let text = std::fs::read_to_string(&changed).expect("read");
    let planted = text.replacen("\"functions\"", "\"function\"", 1);
    assert_ne!(planted, text);
    std::fs::write(&changed, planted).expect("planted");
    std::fs::write(measured.join("hardware/planted.json"), "{}").expect("planted");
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
    assert_eq!(2, said.len(), "{said:#?}");
    assert!(
        said.iter().any(|l| l
            .ends_with("measured/callers/npxs/libSceRandom.json: not what its inputs give now")),
        "{said:#?}"
    );
    assert!(
        said.iter().any(|l| l.ends_with(
            "measured/hardware/planted.json: nothing measure --all regenerates gives this file"
        )),
        "{said:#?}"
    );
    assert!(err.contains("2 difference(s) or failure(s)"), "{err}");
    // --check wrote nothing.
    let mut after = Vec::new();
    tree(&measured, &measured, &mut after);
    assert!(before == after, "--check changed measured/");
    // More files than the planted two were compared: every library, corpus and run.
    assert!(committed.len() > 80, "{} file(s)", committed.len());
}
