//! What the tests pass atlas-external as its inputs, from atlas-testkit (decision-2): the pinned
//! FreeBSD trees, the pinned LLVM's `bin`, the ps4libdoc clone. ⚠ A missing one is a failure naming
//! `cargo xtask bootstrap`, never a skip.
#![allow(dead_code)]

use std::path::PathBuf;

use atlas_external::Tree;

/// The pinned tree whose commit begins with `short`.
pub fn tree(short: &str) -> Tree {
    atlas_testkit::pins::trees::<Tree>()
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
pub struct Scratch(pub atlas_testkit::temp::TempDir);

impl Scratch {
    pub fn new(_name: &str) -> Self {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
}
