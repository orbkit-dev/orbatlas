// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Empty fixture directories, removed on drop and swept after an owner exits or is killed.

// atlas-elftest and the tests of crates that may not depend on testkit or decomp include this file
// by its path, so it includes the one implementation (atlas-decomp's too) the same way.
#[allow(dead_code)]
#[path = "copies.rs"]
mod copies;
#[allow(dead_code)]
#[path = "../../atlas-decomp/src/scratch.rs"]
mod scratch;
#[allow(unused_imports)]
pub use copies::{Of, SharedCopy};
use scratch::Kind;
use std::io;
use std::path::{Path, PathBuf};

/// A unique temporary directory. Keep this owner alive as long as the fixture uses its path.
#[derive(Debug)]
pub struct TempDir(scratch::TempDir, PathBuf);

impl TempDir {
    /// Atomically create an empty directory under `$TMPDIR/orbatlas-<uid>/fixture`, and remove
    /// those whose owner is dead. A static fixture's lock is released by the OS when its process exits.
    pub fn new() -> io::Result<Self> {
        Self::new_in(&std::env::temp_dir())
    }

    /// A unique empty directory in `parent`, for staging that must stay on the same filesystem.
    pub fn new_in(parent: &Path) -> io::Result<Self> {
        let dir = scratch::TempDir::new_in(parent, Kind::Fixture)?;
        let path = dir.path().to_path_buf();
        Ok(Self(dir, path))
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }
}

impl AsRef<Path> for TempDir {
    fn as_ref(&self) -> &Path {
        self.path()
    }
}

impl std::ops::Deref for TempDir {
    type Target = PathBuf;

    fn deref(&self) -> &Self::Target {
        &self.1
    }
}

impl AsRef<std::ffi::OsStr> for TempDir {
    fn as_ref(&self) -> &std::ffi::OsStr {
        self.path().as_os_str()
    }
}
