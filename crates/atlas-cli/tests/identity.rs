// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `atlas-cli identity` (ATL-100.5), read one way: its flags, and a measured/ with no identity
//! file refused. What it lists is atlas-app's `commands::identity`, held over synthetic images in
//! atlas-app's tests/regenerate_kinds.rs.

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
fn identity_takes_its_flags_and_refuses_a_measured_without_its_files() {
    let dir = fixture_temp::TempDir::new().expect("fixture directory");
    std::fs::create_dir_all(dir.join("measured/ps4")).expect("a scratch directory");
    for bad in [
        &["identity", "--nope"][..],
        &["identity", "--library"],
        &["identity", "--library", "a", "--image", "b"],
        &["identity", "--class", "x"],
        &["identity", "x"],
    ] {
        let o = cli(&dir, bad);
        assert_eq!(o.status.code(), Some(2), "{bad:?}");
        assert!(
            String::from_utf8_lossy(&o.stderr).contains("atlas-cli identity [--measured"),
            "{bad:?}"
        );
    }
    // Control: its own flags are read, and a measured/ with no class file is refused, not a usage
    // error.
    let o = cli(&dir, &["identity", "--platform", "ps4", "--class", "0"]);
    assert_eq!(o.status.code(), Some(1), "{:?}", o);
    assert!(String::from_utf8_lossy(&o.stderr).starts_with("FAILED"));
    std::fs::remove_dir_all(&dir).ok();
}
