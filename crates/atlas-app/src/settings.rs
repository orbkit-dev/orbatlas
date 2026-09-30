// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Where the pinned tools are when orbatlas runs (decision-2 amended): every FreeBSD tree, the
//! pinned LLVM's `bin`, mandoc and Ghidra's decomp, as pins.toml pins them and `cargo xtask
//! bootstrap` puts them. The domain crates are handed these and never look anything up.

use std::path::PathBuf;

use atlas_decomp::decomp::Decomp;
use atlas_external::Tree;
use atlas_generate::Pinned;
use atlas_project::pins::{self, Cache, Pins};

/// The pinned tools, located.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Every pinned FreeBSD tree, in pins.toml's order.
    pub trees: Vec<Tree>,
    /// The pinned LLVM's `bin`: its clang lays FreeBSD's structures out.
    pub bin: PathBuf,
    pub mandoc: PathBuf,
    /// Ghidra's console decompiler, for the C (a reading aid, ps4-abi decision-25).
    pub decomp: Decomp,
    /// ps4libdoc's bare clone.
    pub ps4libdoc: PathBuf,
}

impl Settings {
    /// `pins` located in `cache`. A tool that is not where bootstrap puts it is an error naming it.
    pub fn from_pins(pins: &Pins, cache: &Cache) -> Result<Settings, String> {
        let mut trees = Vec::new();
        for t in &pins.freebsd {
            let dir = cache.freebsd(t);
            if !dir.join(".git").exists() {
                return Err(format!("no {}: run `cargo xtask bootstrap`", dir.display()));
            }
            trees.push(Tree {
                name: t.name.clone(),
                commit: t.commit.clone(),
                dir,
            });
        }
        let bin = pins::llvm_bin_in(pins, cache)?;
        let mandoc = cache.mandoc(&pins.mandoc).join("bin/mandoc");
        let decomp = Decomp::at(&cache.ghidra(&pins.ghidra));
        for tool in [&mandoc, &decomp.binary] {
            if !tool.is_file() {
                return Err(format!(
                    "no {}: run `cargo xtask bootstrap`",
                    tool.display()
                ));
            }
        }
        Ok(Settings {
            trees,
            bin,
            mandoc,
            decomp,
            ps4libdoc: cache.ps4libdoc(),
        })
    }

    /// The pins this orbatlas was built with, in the cache under `$HOME`.
    pub fn located() -> Result<Settings, String> {
        Settings::from_pins(&Pins::built()?, &Cache::from_env()?)
    }

    /// What the generator is handed: the trees, clang and mandoc.
    pub fn pinned(&self) -> Pinned {
        Pinned::new(self.trees.clone(), self.bin.clone(), self.mandoc.clone())
    }
}

/// The settings this process runs with, located once ([`Settings::located`]): what every reader of
/// a pinned tool in the session takes, as ps4-abi's did the repository's pins.toml.
pub fn current() -> Result<&'static Settings, String> {
    static CURRENT: std::sync::OnceLock<Result<Settings, String>> = std::sync::OnceLock::new();
    CURRENT
        .get_or_init(Settings::located)
        .as_ref()
        .map_err(Clone::clone)
}

/// The generator's pinned inputs from [`current`], made once: the constant families and the
/// headers read through it are each read once per process.
pub fn pinned() -> Result<&'static Pinned, String> {
    static PINNED: std::sync::OnceLock<Result<Pinned, String>> = std::sync::OnceLock::new();
    PINNED
        .get_or_init(|| current().map(Settings::pinned))
        .as_ref()
        .map_err(Clone::clone)
}

/// The pinned trees' headers, as check looks a `freebsd` source up in them: [`pinned`]'s, or, where
/// the tools are not located, lookups that each say so.
pub fn headers() -> &'static dyn atlas_choices::names::HeaderMembers {
    match pinned() {
        Ok(p) => p.headers(),
        Err(_) => &Unlocated,
    }
}

/// The constant families as check reads them, through [`headers`].
pub fn families() -> atlas_generate::progress::FamiliesOf<'static> {
    atlas_generate::progress::FamiliesOf(headers())
}

/// No pinned header can be read: the tools are not where bootstrap puts them.
struct Unlocated;

impl atlas_choices::names::HeaderMembers for Unlocated {
    fn member(&self, _: &str, _: &str) -> Result<atlas_choices::names::HeaderMember, String> {
        Err(current().err().unwrap_or_default())
    }
}

/// The constant families read from the pinned trees by the pinned clang ([`Pinned::families`]):
/// what the Constants view and the decompiler read, as check holds a set to them; where the tools
/// are not located, reads that each say so.
pub fn pinned_families() -> &'static dyn atlas_external::constants::Families {
    static FAMILIES: std::sync::OnceLock<Option<atlas_external::constants::Pinned<'static>>> =
        std::sync::OnceLock::new();
    match FAMILIES.get_or_init(|| pinned().ok().map(Pinned::families)) {
        Some(f) => f,
        None => &crate::generator::NoFamilies,
    }
}

/// The pinned tree named `name` (`11`), where the settings are located.
pub fn tree(name: &str) -> Option<&'static Tree> {
    current().ok()?.trees.iter().find(|t| t.name == name)
}
