// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The copies of a commit of the reference data that test processes share and keep between runs
//! (atl-108.22), about half a gigabyte each. Opening one removes the older ones nobody uses.
//!
//! `<parent>/orbatlas-<uid>/<of>/<commit>` is a copy and `<commit>.lock` beside it the file each of
//! its users holds locked, shared, while it lives. A sweep takes that lock exclusively, without
//! waiting, so it gets only what no living process uses. It keeps the copy made last, used or not.
//! The locks and the namespace are `scratch.rs`'s.
//!
//! A copy appears and disappears whole, by a rename: it is made in, and removed from, a `TempDir`,
//! which is swept by itself when its process is killed. Makers do not wait for each other: the
//! first to finish wins, and the others use its copy.
//!
//! A copy without a lock file has no known users and is left alone. So are those of the code before
//! atl-108.22, `<parent>/orbatlas-reference-<commit>` and `<parent>/orbatlas-project-<commit>`:
//! that code locks nothing, and no sweep looks there. Where files cannot be locked at all, the
//! copy is `unlocked-<commit>`, which no sweep looks at either.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::scratch::{self, Host, Kind, TempDir};

/// What is copied: each has a directory of its own, and a sweep stays in it.
#[derive(Clone, Copy, Debug)]
pub enum Of {
    /// The data directories of the commit.
    Reference,
    /// The project the commit holds, checked out.
    Project,
}

impl Of {
    fn name(self) -> &'static str {
        match self {
            Self::Reference => "reference",
            Self::Project => "project",
        }
    }
}

/// A copy in use: no sweep removes it while this value lives. ⚠ Read only.
#[derive(Debug)]
pub struct SharedCopy {
    path: PathBuf,
    // None: files cannot be locked here.
    _lock: Option<File>,
}

impl SharedCopy {
    /// The copy of `commit` in the temporary directory, made by `make` (handed an empty directory)
    /// when there is none.
    pub fn open(of: Of, commit: &str, make: impl FnOnce(&Path)) -> io::Result<Self> {
        Self::open_on(Host::REAL, &std::env::temp_dir(), of, commit, make)
    }

    pub fn open_on(
        host: Host,
        parent: &Path,
        of: Of,
        commit: &str,
        make: impl FnOnce(&Path),
    ) -> io::Result<Self> {
        if !is_commit(commit) {
            let why = format!("{commit}: not a commit's 40 digits");
            return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
        }
        fs::create_dir_all(parent)?;
        let parent = fs::canonicalize(parent)?;
        let scope = scratch::scope(host, &parent, of.name())?;
        let lock = share(host, &scope.join(format!("{commit}.lock")))?;
        let path = match lock {
            Some(_) => scope.join(commit),
            None => scope.join(format!("unlocked-{commit}")),
        };
        if !path.is_dir() {
            let part = TempDir::new_on(host, &parent, Kind::Fixture)?;
            make(part.path());
            if let Err(e) = fs::rename(part.path(), &path) {
                // Another process may have finished first: its copy is the same commit's.
                if !path.is_dir() {
                    return Err(e);
                }
            }
        }
        // After ours is there and locked: it is never what the sweep removes.
        sweep(host, &parent, &scope);
        Ok(Self { path, _lock: lock })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// The lock file at `path`, made when it is missing and held shared. None where files cannot be
/// locked.
fn share(host: Host, path: &Path) -> io::Result<Option<File>> {
    loop {
        // Never truncated: another process may hold it.
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        match scratch::hold(host.try_lock_shared, &file, path) {
            Ok(true) => return Ok(Some(file)),
            // A sweep holds it, for one rename, or has removed it: then the copy is made again.
            Ok(false) => std::thread::sleep(Duration::from_millis(1)),
            Err(_) => return Ok(None),
        }
    }
}

/// When a copy was made, and its name for two made at once. None: there is no directory.
fn made(scope: &Path, commit: &str) -> io::Result<Option<(SystemTime, String)>> {
    match fs::symlink_metadata(scope.join(commit)) {
        Ok(meta) if meta.is_dir() => Ok(Some((meta.modified()?, commit.to_string()))),
        Ok(_) => Err(io::Error::other("not a directory")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Remove the copies of `scope` that nobody uses, but the one made last. What cannot be read,
/// locked or moved is left alone. With nothing to remove this reads one directory of a few entries.
fn sweep(host: Host, parent: &Path, scope: &Path) {
    let Ok(entries) = fs::read_dir(scope) else {
        return;
    };
    let names: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    let newest = names
        .iter()
        .filter(|n| is_commit(n))
        .filter_map(|n| made(scope, n).ok().flatten())
        .max();
    let old =
        |commit: &str| matches!(made(scope, commit), Ok(made) if made.is_none() || made < newest);
    for commit in names.iter().filter_map(|n| n.strip_suffix(".lock")) {
        if !is_commit(commit) || !old(commit) {
            continue;
        }
        let at = scope.join(format!("{commit}.lock"));
        // For writing too: NFS locks no other file exclusively.
        let Ok(file) = File::options().read(true).write(true).open(&at) else {
            continue;
        };
        // Asked again once it is ours: it may have been removed and made anew meanwhile.
        if !matches!(scratch::hold(host.try_lock, &file, &at), Ok(true)) || !old(commit) {
            continue;
        }
        remove(host, parent, &scope.join(commit), &at, file);
    }
}

/// Remove a copy whose lock is held exclusively: moved away at once, so that no kill leaves half of
/// it under its name, and deleted once the lock is released, so that nobody waits for that.
fn remove(host: Host, parent: &Path, copy: &Path, lock: &Path, held: File) {
    let mut away = None;
    if copy.is_dir() {
        let Ok(dir) = TempDir::new_on(host, parent, Kind::Fixture) else {
            return;
        };
        if fs::rename(copy, dir.path()).is_err() {
            return;
        }
        away = Some(dir);
    }
    let _ = fs::remove_file(lock);
    drop(held);
    drop(away);
}

fn is_commit(name: &str) -> bool {
    name.len() == 40 && name.bytes().all(|b| b.is_ascii_hexdigit())
}
