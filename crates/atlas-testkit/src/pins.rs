// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! pins.toml and the cache (atlas-project's, decision-2 amended), and each pinned input on this
//! machine as a test finds it: the workspace's pins in the cache under `$HOME`. ⚠ Only a test or
//! xtask reads the environment for them; the application is handed its paths.

pub use atlas_project::pins::*;

use std::path::PathBuf;

/// The pinned LLVM's `bin` on this machine. ⚠ Missing it is a failure, never a skip.
pub fn llvm_bin() -> Result<PathBuf, String> {
    llvm_bin_in(&Pins::workspace()?, &Cache::from_env()?)
}

/// The pinned mandoc on this machine, built by `cargo xtask bootstrap`.
pub fn mandoc() -> Result<PathBuf, String> {
    let pins = Pins::workspace()?;
    let bin = Cache::from_env()?.mandoc(&pins.mandoc).join("bin/mandoc");
    if bin.is_file() {
        Ok(bin)
    } else {
        Err(format!("no {}: run `cargo xtask bootstrap`", bin.display()))
    }
}

/// The pinned FreeBSD tree `name` (`11`, `9`) on this machine.
pub fn freebsd(name: &str) -> Result<PathBuf, String> {
    let pins = Pins::workspace()?;
    let tree = pins
        .freebsd
        .iter()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("pins.toml pins no FreeBSD {name}"))?;
    let dir = Cache::from_env()?.freebsd(tree);
    if dir.join(".git").exists() {
        Ok(dir)
    } else {
        Err(format!("no {}: run `cargo xtask bootstrap`", dir.display()))
    }
}

/// The bare clone of ps4libdoc on this machine, where `cargo xtask bootstrap` put it.
pub fn ps4libdoc() -> Result<PathBuf, String> {
    let dir = Cache::from_env()?.ps4libdoc();
    if dir.join("HEAD").is_file() {
        Ok(dir)
    } else {
        Err(format!("no {}: run `cargo xtask bootstrap`", dir.display()))
    }
}

/// The root of the pinned Ghidra build on this machine: `bin/decomp`, `bin/sleigh`, and
/// `sleighhome/`, what `SLEIGHHOME` names for decomp.
pub fn ghidra() -> Result<PathBuf, String> {
    let pins = Pins::workspace()?;
    let root = Cache::from_env()?.ghidra(&pins.ghidra);
    if root.join("bin/decomp").is_file() {
        Ok(root)
    } else {
        Err(format!(
            "no {}: run `cargo xtask bootstrap`",
            root.join("bin/decomp").display()
        ))
    }
}

/// Every FreeBSD tree pins.toml pins, in its order, each where bootstrap fetched it, made from its
/// name, commit and checkout: `atlas_external::Tree`, which atlas-testkit may not hold. ⚠ A missing
/// tree panics, naming `cargo xtask bootstrap`: a test fails, never skips.
pub fn trees<T: From<(String, String, PathBuf)>>() -> Vec<T> {
    let pins = Pins::workspace().unwrap_or_else(|e| panic!("pins.toml: {e}"));
    assert!(pins.freebsd.len() >= 2, "{:?}", pins.freebsd);
    pins.freebsd
        .iter()
        .map(|t| {
            let dir = freebsd(&t.name).unwrap_or_else(|e| panic!("{e}"));
            T::from((t.name.clone(), t.commit.clone(), dir))
        })
        .collect()
}
