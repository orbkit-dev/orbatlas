// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `atlas-cli notes` and `fill-reading-fingerprints`, read one way: its flags, and a directory that is no project refused. What they
//! do is atlas-app's, held over tiny's project in its tests/notes.rs and reading_fingerprints.rs.

// Reuse the std-only fixture owner without adding a dependency across the layer fence.
#[path = "../../atlas-testkit/src/temp.rs"]
mod fixture_temp;

use std::path::Path;
use std::process::{Command, Output};

fn cli(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
        .args(args)
        .current_dir(dir)
        .env_remove("ORBATLAS_STORE")
        .output()
        .expect("the binary runs")
}

#[test]
fn notes_takes_its_flags_and_refuses_what_is_no_project() {
    let dir = fixture_temp::TempDir::new().expect("fixture directory");
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    // A flag it does not take, or a value missing, is a usage error, the usage naming notes.
    for bad in [
        &["notes", "--nope"][..],
        &["notes", "--library"],
        &["notes", "x"],
    ] {
        let o = cli(&dir, bad);
        assert_eq!(o.status.code(), Some(2), "{bad:?}");
        assert!(String::from_utf8_lossy(&o.stderr).contains("atlas-cli notes [--library"));
    }
    // Control: its own flags are read, and the directory, no project, is refused, not a usage
    // error.
    let o = cli(&dir, &["notes", "--library", "libSceTiny", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).starts_with("REFUSED"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn fill_reading_fingerprints_takes_its_flags_and_says_what_it_cannot_notice() {
    let dir = fixture_temp::TempDir::new().expect("fixture directory");
    for bad in [
        &["fill-reading-fingerprints", "--nope"][..],
        &["fill-reading-fingerprints", "--library"],
        &["fill-reading-fingerprints", "--platform", "synthetic"],
        &["fill-reading-fingerprints", "x"],
    ] {
        let o = cli(&dir, bad);
        assert_eq!(o.status.code(), Some(2), "{bad:?}");
        let said = String::from_utf8_lossy(&o.stderr).into_owned();
        assert!(said.contains("atlas-cli fill-reading-fingerprints [--platform"));
        assert!(said.contains("A name that passed to another variable before this ran cannot"));
    }
    // Control: its own flags are read, and the directory, no project, is refused.
    let good = "fill-reading-fingerprints --platform ps4 --library libSceTiny --dry-run";
    let o = cli(&dir, &good.split(' ').collect::<Vec<_>>());
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).starts_with("REFUSED"));
}
