// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The pins a running orbatlas reads its tools by are pins.toml as it was built (decision-2
//! amended).

use atlas_project::pins::Pins;

/// What was built in is the workspace's pins.toml. The control: a pins.toml with another FreeBSD
/// commit reads as other pins, so the comparison can fail.
#[test]
fn the_built_pins_are_the_workspaces() {
    let built = Pins::built().expect("built in");
    assert_eq!(Pins::workspace().expect("pins.toml"), built);
    let text = std::fs::read_to_string(atlas_project::pins::workspace_root().join("pins.toml"))
        .expect("pins.toml");
    let commit = &built.freebsd[0].commit;
    let other = text.replacen(commit.as_str(), &"0".repeat(40), 1);
    assert_ne!(other, text, "the plant took");
    assert_ne!(Pins::parse(&other).expect("parses"), built);
}
