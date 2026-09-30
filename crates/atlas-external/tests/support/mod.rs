//! What the tests pass atlas-external as its inputs, from atlas-testkit (decision-2): the pinned
//! FreeBSD trees, the pinned LLVM's `bin`, the ps4libdoc clone. ⚠ A missing one is a failure naming
//! `cargo xtask bootstrap`, never a skip.
#![allow(dead_code)]

use std::path::PathBuf;

use atlas_external::Tree;
use atlas_testkit::pins::Pins;

/// Every FreeBSD tree pins.toml pins, in its order, each where bootstrap fetched it.
pub fn trees() -> Vec<Tree> {
    let pins = Pins::workspace().expect("pins.toml");
    assert!(pins.freebsd.len() >= 2, "{:?}", pins.freebsd);
    pins.freebsd
        .iter()
        .map(|t| Tree {
            name: t.name.clone(),
            commit: t.commit.clone(),
            dir: atlas_testkit::pins::freebsd(&t.name).unwrap_or_else(|e| panic!("{e}")),
        })
        .collect()
}

/// The pinned tree whose commit begins with `short`.
pub fn tree(short: &str) -> Tree {
    trees()
        .into_iter()
        .find(|t| t.commit.starts_with(short))
        .unwrap_or_else(|| panic!("pins.toml pins no FreeBSD tree at {short}"))
}

/// The pinned LLVM's `bin`, which holds the clang the headers are read with.
pub fn bin() -> PathBuf {
    atlas_testkit::pins::llvm_bin().unwrap_or_else(|e| panic!("{e}"))
}

/// The bare clone of ps4libdoc.
pub fn ps4libdoc() -> PathBuf {
    atlas_testkit::pins::ps4libdoc().unwrap_or_else(|e| panic!("{e}"))
}

/// A scratch directory, removed when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("atlas-external-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}
