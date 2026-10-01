// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.11 on the owner's store: atlas-cli's `measure` gives ps4-abi's measured/libSceRandom.json at
//! b2e04c4 byte for byte, as decision-11 renames it, but for the measuring tool's revision, and `store verify` and `list` read
//! the store as ps4-abi's did. The store is read only. ATL-11 (ATL-5.7's parity, which was
//! atlas-measure's tests/parity.rs): `measure --all --check`, in a project made from the reference
//! with its measured/ renamed so, finds every file of it what the store gives, but for two
//! planted differences. With a warm sweep cache (`$ORBATLAS_SWEEP_CACHE`, default
//! `~/.cache/ps4-abi-sweep`, keyed by the measuring digest) that takes half a minute in release; cold, about 45
//! minutes.
//!
//! ⚠ Ignored by `cargo test`: they read the store. `cargo xtask store-tests` runs them with
//! `$ORBATLAS_STORE` set; without it they fail, never skip.

#[path = "../../orbatlas/tests/support/mod.rs"]
mod support;
// decision-11's rename (atlas-testkit's, by its path: a front end's tests may not hold atlas-testkit).
#[path = "../../atlas-testkit/src/rename.rs"]
#[allow(dead_code)]
mod rename;
// decision-14's mask, which the reference's runs predate (atlas-testkit's, by its path).
#[path = "../../atlas-testkit/src/mask.rs"]
#[allow(dead_code)]
mod mask;

use std::path::Path;
use std::process::{Command, Output};

/// ps4-abi's measuring digest at b2e04c4, which its files name as the tool's revision.
const THEIR_DIGEST: &str = "559afa7d3f0883c9d8c701d68ab98fb873e3a3332aacc5b243cfc9f7fc0a9159";
const CALLERS_NAME: &str = "system modules, /system/common/lib, firmware 11.00";

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
        .args(args)
        .env("ORBATLAS_STORE", support::store())
        .output()
        .expect("the binary runs")
}

/// Every `sha256:<64 hex>` in `text` written as ps4-abi's digest: the one field allowed to differ.
fn as_theirs(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("\"sha256:") {
        let (head, tail) = rest.split_at(i + "\"sha256:".len());
        out.push_str(head);
        let hex = tail.get(..64).unwrap_or_default();
        if hex.len() == 64
            && hex.bytes().all(|b| b.is_ascii_hexdigit())
            && tail[64..].starts_with('"')
        {
            out.push_str(THEIR_DIGEST);
            rest = &tail[64..];
        } else {
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn measure_gives_ps4_abis_measured_file_from_the_store() {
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
    let theirs = rename::renamed(&support::committed("measured/libSceRandom.json"));
    assert!(
        as_theirs(&ours) == theirs,
        "measured/libSceRandom.json is not ps4-abi's"
    );
    // The control: without the system modules as callers there are no ceilings, and the file is
    // not ps4-abi's.
    let o = cli(&base);
    assert_eq!(Some(0), o.status.code());
    assert!(as_theirs(&String::from_utf8_lossy(&o.stdout)) != theirs);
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

/// ps4-abi's file as this build writes it: decision-11's rename, and this build's digest where
/// ps4-abi's was. Nothing else may differ.
fn as_ours(text: &str) -> String {
    rename::renamed(text).replace(
        &format!("sha256:{THEIR_DIGEST}"),
        &format!(
            "sha256:{}",
            atlas_app::commands::project::running().measuring_digest
        ),
    )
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
    let file = s.join("orbatlas.toml");
    let text = std::fs::read_to_string(&file).expect("orbatlas.toml");
    let needs = "needs = [\"ps4/firmware/11.00\", \"ps4/callers/npxs\", \
                 \"ps4/callers/cusa-03173\", \"ps4/callers/cusa-05952\"]";
    assert!(text.contains("needs = []"), "{text}");
    let text = text.replace("needs = []", needs)
        + "\n[pins.freebsd-11]\nsource = \"https://github.com/freebsd/freebsd-src\"\n\
           commit = \"5ed7eb0d97ba4436218e810f61bd059acba984c2\"\n";
    std::fs::write(&file, text).expect("written");
    // The runs as orbdata holds them, the user id masked (decision-14).
    let masked = s.join("hardware-masked");
    let shas = mask::hardware(&s.join("hardware"), &masked, &|b| {
        use sha2::Digest;
        format!("{:x}", sha2::Sha256::digest(b))
    })
    .expect("masked");
    std::fs::remove_dir_all(s.join("hardware")).expect("removed");
    std::fs::rename(&masked, s.join("hardware")).expect("moved");
    let measured = s.join("measured");
    let mut committed = Vec::new();
    tree(&measured, &measured, &mut committed);
    for (rel, bytes) in &committed {
        if rel != "README.md" {
            let text = mask::measured(&String::from_utf8(bytes.clone()).expect("UTF-8"), &shas);
            std::fs::write(measured.join(rel), as_ours(&text)).expect("written");
        }
    }
    // The controls, planted: a byte of one file changed outside the rename, and a file nothing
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
