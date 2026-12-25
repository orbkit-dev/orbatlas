// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Temporary directories that outlive neither their owner nor its death (atl-108.21).
//!
//! `<parent>/orbatlas-<uid>/<kind>/<pid>-<serial>` is a directory and `<pid>-<serial>.lock` beside
//! it the file its owner holds locked (flock) while it lives. Drop removes both. What Drop never
//! ran for (a static, a killed process) is removed by the next allocation of its kind, in any
//! process: the operating system releases a dead process's locks, so a lock that can be taken is
//! an abandoned one, whatever process has its pid now.
//!
//! Only a directory with a free lock file is ever removed. The lock is taken before the directory
//! is made and removed after it, so an owner killed at any point leaves a lock to find it by; a
//! directory without one has no known owner and is left alone.
//!
//! Nobody waits for another process, which may be suspended. So a sweep may take a new lock file
//! before its maker does. The maker sees that and takes another name, and it makes the directory
//! only once it holds the lock of the file that is there: no sweep finds a directory with a lock
//! file that its living owner does not hold. Where files cannot be locked at all, the directory is
//! `unlocked-<pid>-<serial>`, which no sweep looks at.
//!
//! It is not atlas-shared's: that crate's root is measuring code (decision-26), so a module added
//! there moves every digest of measured/. atlas-testkit's `temp.rs` compiles this file by its path, so its tests are in
//! `tests/scratch.rs`, not here. The copies test processes share are atlas-testkit's `copies.rs`,
//! which uses the locks and the namespace of this file.

use std::fs::{self, File, TryLockError};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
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

/// What is asked of the operating system, for the tests to answer otherwise.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Host {
    /// The user whose files a new one in this directory is.
    pub user: fn(&Path) -> io::Result<u32>,
    pub try_lock: TryLock,
    /// For the copies many processes use at once (atlas-testkit's `copies.rs`).
    pub try_lock_shared: TryLock,
}

type TryLock = fn(&File) -> Result<(), TryLockError>;

impl Host {
    pub const REAL: Self = Self {
        user,
        try_lock: File::try_lock,
        try_lock_shared: File::try_lock_shared,
    };
}

/// An empty directory of this owner's own. It may be renamed away to publish it.
#[derive(Debug)]
pub struct TempDir {
    path: PathBuf,
    // Closed, and so released, only after Drop has removed the directory. None: files cannot be
    // locked here.
    lock: Option<Locked>,
}

impl TempDir {
    /// One in the temporary directory, which is made when it is missing.
    pub fn new(kind: Kind) -> io::Result<Self> {
        let parent = std::env::temp_dir();
        fs::create_dir_all(&parent)?;
        Self::new_in(&parent, kind)
    }

    /// One under `parent`, for a directory that must be on `parent`'s filesystem.
    pub fn new_in(parent: &Path, kind: Kind) -> io::Result<Self> {
        Self::new_on(Host::REAL, parent, kind)
    }

    #[doc(hidden)]
    pub fn new_on(host: Host, parent: &Path, kind: Kind) -> io::Result<Self> {
        let parent = fs::canonicalize(parent)?;
        let scope = scope(host, &parent, kind.name())?;
        sweep(host, &scope);
        Self::reserve(host, &scope)
    }

    fn reserve(host: Host, scope: &Path) -> io::Result<Self> {
        loop {
            let path = scope.join(unique());
            if fs::symlink_metadata(&path).is_ok() {
                continue;
            }
            let lock = path.with_extension("lock");
            let file = match File::create_new(&lock) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                file => file?,
            };
            match hold(host.try_lock, &file, &lock) {
                Ok(true) => (),
                // A sweep took the file first, and removes it.
                Ok(false) => continue,
                Err(_) => {
                    let _ = fs::remove_file(&lock);
                    return Self::unlocked(scope);
                }
            }
            if let Err(e) = fs::create_dir(&path) {
                let _ = fs::remove_file(&lock);
                return Err(e);
            }
            return Ok(Self {
                path,
                lock: Some(Locked {
                    path: lock,
                    _file: file,
                }),
            });
        }
    }

    /// A directory no sweep removes: only Drop does.
    fn unlocked(scope: &Path) -> io::Result<Self> {
        loop {
            let path = scope.join(format!("unlocked-{}", unique()));
            match fs::create_dir(&path) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                made => made?,
            }
            return Ok(Self { path, lock: None });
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
        if let (true, Some(lock)) = (gone, &self.lock) {
            let _ = fs::remove_file(&lock.path);
        }
    }
}

#[derive(Debug)]
struct Locked {
    path: PathBuf,
    _file: File,
}

/// Remove the directories of `scope` whose owner is dead. What cannot be read, opened, locked or
/// removed is left alone: a sweep never stops its caller from getting a directory.
fn sweep(host: Host, scope: &Path) {
    let Ok(entries) = fs::read_dir(scope) else {
        return;
    };
    for entry in entries.flatten() {
        let at = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str().and_then(|n| n.strip_suffix(".lock")) else {
            continue;
        };
        if !owner_name(name) {
            continue;
        }
        // For writing too: NFS locks no other file exclusively.
        let Ok(file) = File::options().read(true).write(true).open(&at) else {
            continue;
        };
        if !matches!(hold(host.try_lock, &file, &at), Ok(true)) {
            continue;
        }
        let path = scope.join(name);
        if fs::symlink_metadata(&path).is_ok_and(|meta| !meta.is_dir()) {
            continue;
        }
        // Locked by us now and so ours: this does what its owner's Drop would have done.
        drop(TempDir {
            path,
            lock: Some(Locked {
                path: at,
                _file: file,
            }),
        });
    }
}

/// Take the lock of `file`, opened at `path`, without waiting. False when another holds it, or
/// when `path` is not that file: a symbolic link to it, or its holder has removed it and the name
/// may be taken again.
/// Once true it stays so, for only the holder removes a lock file.
pub(super) fn hold(try_lock: TryLock, file: &File, path: &Path) -> io::Result<bool> {
    match try_lock(file) {
        Ok(()) => (),
        Err(TryLockError::WouldBlock) => return Ok(false),
        Err(TryLockError::Error(e)) => return Err(e),
    }
    let ours = file.metadata()?;
    Ok(fs::symlink_metadata(path)
        .is_ok_and(|there| (there.dev(), there.ino()) == (ours.dev(), ours.ino())))
}

/// `<pid>-<serial>`, once in this process.
fn unique() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{}-{serial}", std::process::id())
}

fn owner_name(name: &str) -> bool {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    name.split_once('-')
        .is_some_and(|(pid, serial)| number(pid) && number(serial))
}

/// The owner of a directory just made in `parent`: std has no geteuid, and this crate no unsafe.
/// Asked once per process: a kill between making and removing it leaves an empty directory.
fn user(parent: &Path) -> io::Result<u32> {
    static UID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    if let Some(uid) = UID.get() {
        return Ok(*uid);
    }
    loop {
        let probe = parent.join(format!("orbatlas-user-{}", unique()));
        match fs::create_dir(&probe) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            made => made?,
        }
        let meta = fs::symlink_metadata(&probe);
        let _ = fs::remove_dir(&probe);
        let uid = meta?.uid();
        return Ok(*UID.get_or_init(|| uid));
    }
}

/// The directory `name` of the user's namespace under `parent`, made when it is missing.
/// `parent` may be every user's (/tmp): each has a namespace of their own.
pub(super) fn scope(host: Host, parent: &Path, name: &str) -> io::Result<PathBuf> {
    let uid = (host.user)(parent)?;
    let namespace = parent.join(format!("orbatlas-{uid}"));
    directory(&namespace, uid)?;
    let scope = namespace.join(name);
    directory(&scope, uid)?;
    Ok(scope)
}

/// A directory of the namespace, `uid`'s alone, never through a symbolic link.
fn directory(path: &Path, uid: u32) -> io::Result<()> {
    match fs::DirBuilder::new().mode(0o700).create(path) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => (),
    }
    let meta = fs::symlink_metadata(path)?;
    let refused = |why: String| Err(io::Error::other(format!("{}: {why}", path.display())));
    if !meta.is_dir() {
        return refused("not a directory".into());
    }
    if meta.uid() != uid {
        return refused(format!("belongs to user {}, not {uid}", meta.uid()));
    }
    Ok(())
}
