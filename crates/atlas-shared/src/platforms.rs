// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The platforms a store holds and a measured file may name, one list (decision-3, amended in
//! ATL-7.10): atlas-project's store and atlas-format's files both read it.

/// The platforms (ps4-abi decision-29 §6b: PS5 beside PS4, and nothing else).
pub const PLATFORMS: &[&str] = &["ps4", "ps5"];

/// Whether `s` is one of [`PLATFORMS`].
pub fn is_platform(s: &str) -> bool {
    PLATFORMS.contains(&s)
}
