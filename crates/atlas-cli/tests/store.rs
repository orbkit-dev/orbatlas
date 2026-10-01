// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.11 on the owner's store: atlas-cli's `measure` gives ps4-abi's measured/libSceRandom.json at
//! b2e04c4 byte for byte, as decision-11 renames it, but for the measuring tool's revision, and `store verify` and `list` read
//! the store as ps4-abi's did. The store is read only. The whole of measured/ is atlas-measure's
//! parity test (tests/parity.rs, ignored: half an hour cold).
//!
//! ⚠ Ignored by `cargo test`: they read the store. `cargo xtask store-tests` runs them with
//! `$ORBATLAS_STORE` set; without it they fail, never skip.

#[path = "../../orbatlas/tests/support/mod.rs"]
mod support;
// decision-11's rename (atlas-testkit's, by its path: a front end's tests may not hold atlas-testkit).
#[path = "../../atlas-testkit/src/rename.rs"]
#[allow(dead_code)]
mod rename;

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
