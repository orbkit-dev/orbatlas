// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! tiny's project measured on both platforms, PS5's module built from tiny.c with other flags, so
//! its code is moved and three of its functions differ from PS4's.

use super::{tiny, Settings};
use atlas_testkit::{sce, temp::TempDir};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

/// What PS5's build changes of PS4's.
pub const CHANGES: &[&str] = &[
    // Functions of its own at the start of the code, so everything after them is moved.
    "-DTINY_SIGNATURE_THUNKS",
    // fnThreeArgs takes a fourth argument: other code.
    "-DTINY_FOURTH_ARG",
    // sceTinyPassesFieldComputed calls another export.
    "-DTINY_OTHER_CALLEE",
    // sceTinyLogs calls an import of another name...
    "-DsceTinyLog=sceTinyLogsElsewhere",
];
/// ...and passes it another string: PS5's build is without this flag of tiny's.
pub const ITS_NAME: &str = "-DTINY_LOGS_ITS_NAME";

/// tiny's project built for one test, which has the process's current directory to itself while it
/// holds this: the project's paths are relative to it, and plain `cargo test` runs a binary's tests
/// as threads of one process.
pub struct Project {
    dir: TempDir,
    pub both: PathBuf,
    _alone: MutexGuard<'static, ()>,
}

fn alone() -> MutexGuard<'static, ()> {
    static ALONE: Mutex<()> = Mutex::new(());
    // A failed test leaves nothing the next one reads.
    ALONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// PS5's module built with `changes` and, unless `texts`, PS4's strings.
pub fn build(settings: &Settings, changes: &[&str], texts: bool) -> Project {
    build_two(settings, &[], changes, texts)
}

/// As [`build`], PS4's module built with `here` beside tiny's own flags.
pub fn build_two(settings: &Settings, here: &[&str], changes: &[&str], texts: bool) -> Project {
    let alone = alone();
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
    let here: Vec<&str> = flags.iter().chain(here).copied().collect();
    let apart = out.join("unmeasured");
    let modules = tiny::Modules {
        copy: None,
        shells: Vec::new(),
        ps5: Some(sce::build_ps5_exporting(&out.join("ps5"), &there, &also).unwrap()),
        tiny: sce::build_exporting(&out, &here, &also).unwrap(),
        caller: sce::build_caller(&out).unwrap(),
        unmeasured: sce::build_exporting_as(&apart, &[], &[], tiny::TINY_UNMEASURED).unwrap(),
        outer: sce::build_caller_as(&apart, tiny::TINY_OUTER, tiny::TINY_UNMEASURED).unwrap(),
    };
    tiny::build(&dir, &modules, settings).unwrap();
    let both = tiny::both(&dir).unwrap();
    Project {
        dir,
        both,
        _alone: alone,
    }
}

impl Drop for Project {
    /// The directory left before it is deleted, so the next test starts in one that exists.
    fn drop(&mut self) {
        std::env::set_current_dir(std::env::temp_dir()).ok();
        let _ = &self.dir;
    }
}
