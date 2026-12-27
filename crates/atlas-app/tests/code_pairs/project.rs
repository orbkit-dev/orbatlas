// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! tiny's project measured on both platforms, PS5's module built from tiny.c with other flags, so
//! its code is moved and three of its functions differ from PS4's.

use super::{tiny, Settings};
use atlas_testkit::{sce, temp::TempDir};
use std::path::PathBuf;

/// What PS5's build changes of PS4's.
pub const CHANGES: &[&str] = &[
    // Functions of its own at the start of the code, so everything after them is moved.
    "-DTINY_SIGNATURE_THUNKS",
    // fnThreeArgs takes a fourth argument: other code.
    "-DTINY_FOURTH_ARG",
    // sceTinyLogs calls an import of another name...
    "-DsceTinyLog=sceTinyLogsElsewhere",
];
/// ...and passes it another string: PS5's build is without this flag of tiny's.
pub const ITS_NAME: &str = "-DTINY_LOGS_ITS_NAME";

/// `<dir>/both`, PS5's module built with `changes` and, unless `texts`, PS4's strings.
pub fn build(settings: &Settings, changes: &[&str], texts: bool) -> (TempDir, PathBuf) {
    let dir = TempDir::new().expect("fixture directory");
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let there: Vec<&str> = flags
        .iter()
        .copied()
        .filter(|f| !(texts && *f == ITS_NAME))
        .chain(changes.iter().copied())
        .collect();
    let apart = out.join("unmeasured");
    let modules = tiny::Modules {
        copy: None,
        shells: Vec::new(),
        ps5: Some(sce::build_ps5_exporting(&out.join("ps5"), &there, &also).unwrap()),
        tiny: sce::build_exporting(&out, &flags, &also).unwrap(),
        caller: sce::build_caller(&out).unwrap(),
        unmeasured: sce::build_exporting_as(&apart, &[], &[], tiny::TINY_UNMEASURED).unwrap(),
        outer: sce::build_caller_as(&apart, tiny::TINY_OUTER, tiny::TINY_UNMEASURED).unwrap(),
    };
    tiny::build(&dir, &modules, settings).unwrap();
    let both = tiny::both(&dir).unwrap();
    (dir, both)
}
