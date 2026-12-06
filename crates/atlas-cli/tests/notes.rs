// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `atlas-cli notes`, read one way: its flags, and a directory that is no project refused. What it
//! lists is atlas-app's `commands::notes`, held over tiny's project in atlas-app's tests/notes.rs.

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
