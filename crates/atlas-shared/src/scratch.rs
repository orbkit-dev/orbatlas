// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Temporary directories that outlive neither their owner nor its death (atl-108.21).
//!
//! `<parent>/orbatlas/<kind>/<pid>-<serial>` is a directory and `<pid>-<serial>.lock` beside it
//! the file its owner holds locked (flock) while it lives. Drop removes both. What Drop never
//! ran for (a static, a killed process) is removed by the next allocation of its kind, in any
//! process: the operating system releases a dead process's locks, so a lock that can be taken is
//! an abandoned one, whatever process has its pid now.
//!
//! Only a directory with a free lock file is ever removed. The lock is taken before the directory
//! is made and removed after it, so an owner killed at any point leaves a lock to find it by; a
//! directory without one has no known owner and is left alone.
//!
//! atlas-testkit's `temp.rs` compiles this file by its path, so its tests are in
//! `tests/scratch.rs`, not here.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// What a directory is for: each kind has a parent of its own, and a sweep stays in it.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Fixture,
    Decomp,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Fixture => "fixture",
            Self::Decomp => "decomp",
        }
    }
}

/// An empty directory of this owner's own. It may be renamed away to publish it.
#[derive(Debug)]
pub struct TempDir {
    path: PathBuf,
    // Closed, and so released, only after Drop has removed the directory.
    lock: Locked,
}

impl TempDir {
    pub fn new(kind: Kind) -> io::Result<Self> {
        Self::new_in(&std::env::temp_dir(), kind)
    }

    /// One under `parent`, for a directory that must be on `parent`'s filesystem.
    pub fn new_in(parent: &Path, kind: Kind) -> io::Result<Self> {
        let namespace = fs::canonicalize(parent)?.join("orbatlas");
        directory(&namespace)?;
        let scope = namespace.join(kind.name());
        directory(&scope)?;
        // Held while a lock file is made and while the free ones are looked for, so that no sweep
        // finds a new lock file before its owner has locked it.
        let gate = open_lock(&scope.join(".lock"), OpenOptions::new().create(true))?;
        gate.lock()?;
        let abandoned = abandoned(&scope);
        let made = Self::reserve(&scope);
        drop(gate);
        // Outside the gate: a large directory takes long, and nobody has to wait for it.
        drop(abandoned);
        made
    }

    fn reserve(scope: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let serial = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = scope.join(format!("{}-{serial}", std::process::id()));
            let lock = path.with_extension("lock");
            let file = match open_lock(&lock, OpenOptions::new().create_new(true)) {
                Ok(file) => file,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            };
            let locked = Locked { path: lock, file };
            let made = locked.file.lock().and_then(|()| fs::create_dir(&path));
            match made {
                Ok(()) => return Ok(Self { path, lock: locked }),
                Err(e) => {
                    // The directory, if there is one, is somebody else's: only the lock is ours.
                    let _ = fs::remove_file(&locked.path);
                    if e.kind() != io::ErrorKind::AlreadyExists {
                        return Err(e);
                    }
                }
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // NotFound: renamed away, or removed by its user. After any other failure the lock file
        // stays, and a later sweep tries again.
        let gone = match fs::remove_dir_all(&self.path) {
            Ok(()) => true,
            Err(e) => e.kind() == io::ErrorKind::NotFound,
        };
        if gone {
            let _ = fs::remove_file(&self.lock.path);
        }
    }
}

#[derive(Debug)]
struct Locked {
    path: PathBuf,
    file: File,
}

/// The directories of `scope` whose owner is dead, each locked by us now and so ours: dropping
/// them does what their owner's Drop would have done. What cannot be read,
/// opened or locked is left alone: a sweep never stops its caller from getting a directory.
fn abandoned(scope: &Path) -> Vec<TempDir> {
    let Ok(entries) = fs::read_dir(scope) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let lock = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str().and_then(|n| n.strip_suffix(".lock")) else {
            continue;
        };
        if !owner_name(name) {
            continue;
        }
        let Ok(file) = open_lock(&lock, &mut OpenOptions::new()) else {
            continue;
        };
        match file.try_lock() {
            Ok(()) => (),
            Err(TryLockError::WouldBlock | TryLockError::Error(_)) => continue,
        }
        // An owner that ended between the open and the lock has removed its files itself, and the
        // lock just taken is of no file; its name may be taken again once the gate is open.
        let path = scope.join(name);
        if fs::symlink_metadata(&lock).is_err()
            || fs::symlink_metadata(&path).is_ok_and(|meta| !meta.is_dir())
        {
            continue;
        }
        found.push(TempDir {
            path,
            lock: Locked { path: lock, file },
        });
    }
    found
}

fn owner_name(name: &str) -> bool {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    name.split_once('-')
        .is_some_and(|(pid, serial)| number(pid) && number(serial))
}

/// A lock file, never through a symbolic link.
fn open_lock(path: &Path, options: &mut OpenOptions) -> io::Result<File> {
    if fs::symlink_metadata(path).is_ok_and(|meta| !meta.is_file()) {
        return Err(io::Error::other(format!(
            "{}: not a regular file",
            path.display()
        )));
    }
    options.read(true).write(true).open(path)
}

/// A directory of the namespace, never through a symbolic link.
fn directory(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            if fs::symlink_metadata(path)?.is_dir() {
                Ok(())
            } else {
                Err(io::Error::other(format!(
                    "{}: not a directory",
                    path.display()
                )))
            }
        }
        made => made,
    }
}
