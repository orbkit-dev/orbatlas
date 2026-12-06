// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-102: the syscall selector is required, parsed, and passed to the application command.
// Reuse the std-only fixture owner without adding a dependency across the layer fence.
#[path = "../../atlas-testkit/src/temp.rs"]
mod fixture_temp;

use std::process::Command;

#[test]
fn kernel_requires_a_number_and_accepts_a_platform() {
    let dir = fixture_temp::TempDir::new().expect("fixture directory");
    std::fs::create_dir_all(dir.join("measured/ps5")).unwrap();
    for args in [
        vec!["kernel"],
        vec!["kernel", "--syscall"],
        vec!["kernel", "--syscall", "x"],
        vec!["kernel", "--syscall", "-1"],
        vec!["kernel", "--syscall", "612", "--nope"],
    ] {
        let o = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
            .args(&args)
            .current_dir(&dir)
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(2), "{args:?}: {o:?}");
    }
    // Control: a valid number selects PS5; an empty measurement has nothing to list.
    let o = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
        .args(["kernel", "--syscall", "612", "--platform", "ps5"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(o.status.success(), "{o:?}");
    assert!(String::from_utf8_lossy(&o.stdout).starts_with("ps5 syscall 612;"));
    // Default PS4 is absent: this is an input failure, not a usage error.
    let o = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
        .args(["kernel", "--syscall", "612"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("no measurements"));
    std::fs::remove_dir_all(dir).unwrap();
}
