// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The ioctl decoding the C comments with (atlas_shared::ioccom, ps4-abi ABI-165) holds its constants to the
//! pinned tree's sys/sys/ioccom.h (ps4-abi's abi-session/tests/bound_sets.rs, ATL-5.8). The control:
//! a perturbed constant is caught. ⚠ A missing tree is a failure, never a skip.

use atlas_shared::ioccom::{disagreement, HEADER};

#[test]
fn the_ioctl_rule_is_the_pinned_headers() {
    let pins = atlas_testkit::pins::Pins::workspace().expect("pins.toml");
    let tree =
        atlas_testkit::pins::freebsd(&pins.freebsd[0].name).unwrap_or_else(|e| panic!("{e}"));
    let header = tree.join(HEADER);
    let text =
        std::fs::read_to_string(&header).unwrap_or_else(|e| panic!("{}: {e}", header.display()));
    assert_eq!(None, disagreement(&text));
    assert_eq!(
        Some("IOC_IN"),
        disagreement(&text.replace("0x80000000", "0x80000008"))
    );
}
