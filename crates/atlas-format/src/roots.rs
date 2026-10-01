// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Roots (ps4-abi decision-29 §0, §1), as far as both atlas-measure and atlas-generate need them
//! (decision-8): the platforms a file may name, firmwares compared, and the other firmwares' roots
//! under `measured/firmware/`. Carried from ps4-abi's `abi-core/src/roots.rs`; the readers of
//! several roots together (generate, check, progress) are atlas-generate's.

use std::cmp::Ordering;
use std::path::Path;

/// The platforms a file may name (ps4-abi decision-29 §6b: PS5 beside PS4, and nothing else).
pub const PLATFORMS: &[&str] = &["ps4", "ps5"];

/// Whether `s` is a platform a file may name.
pub fn is_platform(s: &str) -> bool {
    PLATFORMS.contains(&s)
}

/// `a` against `b` as firmwares, `<major>.<minor>` compared as numbers: 9.00 is older than 11.00.
pub fn compare(a: &str, b: &str) -> Ordering {
    let key = |s: &str| -> (u32, u32) {
        let (major, minor) = s.split_once('.').unwrap_or((s, ""));
        (major.parse().unwrap_or(0), minor.parse().unwrap_or(0))
    };
    key(a).cmp(&key(b)).then_with(|| a.cmp(b))
}

/// The names of the directories under `measured/firmware/`, sorted as firmwares.
pub fn firmware_dirs(measured: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(measured.join("firmware"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort_by(|a, b| compare(a, b));
    out
}
