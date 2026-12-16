//! Cargo, rather than package ownership guesses, determines the consumers of changed paths.
//! This module is also compiled by the std-only pre-Cargo entry point in xtask/restore-mtimes.rs.

use std::collections::BTreeSet;
use std::fs::{self, File, FileTimes};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::git;

const STATE: &str = "target/debug/ci-source-state";
const VERSION: &str = "atlas-ci-source-state-v1";
// actions/cache allows ten lookup keys total, including the exact primary key.
const RESTORE_ANCESTORS: usize = 9;

/// Full commit keys, nearest first. Actions treats restore keys as prefixes, so never emit
/// the dependency-only prefix: it could select an unrelated pre-rebase branch cache.
pub fn restore_keys(root: &Path, prefix: &str) -> Result<String, String> {
    if prefix.is_empty() || prefix.contains(['\n', '\r']) {
        return Err("restore keys require a nonempty single-line prefix".into());
    }
    let history = output(
        root,
        &[
            "rev-list",
            "--first-parent",
            "--skip=1",
            &format!("--max-count={RESTORE_ANCESTORS}"),
            "HEAD",
        ],
    )?;
    let history = String::from_utf8(history).map_err(|e| e.to_string())?;
    Ok(history
        .lines()
        .map(|sha| format!("{prefix}{sha}\n"))
        .collect())
}

// Every supported Rust build is newer than this fixed timestamp (2000-01-01 UTC).
fn old() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(946_684_800)
}

fn output(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = git::git()
        .current_dir(root)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(out.stdout)
}

fn head(root: &Path) -> Result<String, String> {
    String::from_utf8(output(root, &["rev-parse", "HEAD"])?)
        .map(|s| s.trim().into())
        .map_err(|e| e.to_string())
}

fn clean(root: &Path) -> Result<(), String> {
    if !output(root, &["status", "--porcelain", "--untracked-files=no"])?.is_empty() {
        return Err("source mtimes require a clean tracked checkout".into());
    }
    Ok(())
}

/// Called only after a successful build, immediately before saving this cache key.
pub fn record(root: &Path, key: &str) -> Result<(), String> {
    if key.is_empty() || key.contains(['\n', '\r']) {
        return Err("cache state requires a nonempty single-line key".into());
    }
    clean(root)?;
    let commit = head(root)?;
    let path = root.join(STATE);
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(path, format!("{VERSION}\n{key}\n{commit}\n")).map_err(|e| e.to_string())
}

fn cold(key: &str, reason: &str) -> Result<(), String> {
    super::timings::cache(key, &format!("cold: {reason}"))?;
    println!("source mtimes: cold ({reason}); checkout mtimes unchanged");
    Ok(())
}

fn paths(bytes: &[u8]) -> Result<Vec<PathBuf>, String> {
    bytes
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| {
            #[cfg(unix)]
            {
                use std::os::unix::ffi::OsStrExt;
                Ok(PathBuf::from(std::ffi::OsStr::from_bytes(s)))
            }
            #[cfg(not(unix))]
            {
                std::str::from_utf8(s)
                    .map(PathBuf::from)
                    .map_err(|e| e.to_string())
            }
        })
        .collect()
}

fn ancestors(path: &Path, dirs: &mut BTreeSet<PathBuf>) {
    let mut parent = path.parent();
    while let Some(dir) = parent {
        dirs.insert(dir.to_path_buf());
        parent = dir.parent();
    }
}

fn checkout_dirs(root: &Path) -> Result<BTreeSet<PathBuf>, String> {
    // Include empty source directories too. Exclude Git metadata and ignored build/input
    // directories: cached output times must remain newer than normalized source times.
    let ignored: BTreeSet<_> = paths(&output(
        root,
        &[
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "-z",
        ],
    )?)?
    .into_iter()
    .collect();
    let mut dirs = BTreeSet::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(root.join(&dir)).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = dir.join(entry.file_name());
            if entry.file_name() != ".git"
                && !ignored.contains(&path)
                && entry.file_type().map_err(|e| e.to_string())?.is_dir()
            {
                pending.push(path);
            }
        }
        dirs.insert(dir);
    }
    Ok(dirs)
}

fn timestamp(path: &Path, time: SystemTime) -> Result<(), String> {
    // Never follow a tracked symlink out of the checkout. touch -h is supported by both CI OSes;
    // ordinary files/directories use Rust's set_times, preserving access times.
    if fs::symlink_metadata(path)
        .map_err(|e| e.to_string())?
        .is_symlink()
    {
        let mut cmd = std::process::Command::new("touch");
        cmd.arg("-h");
        if time == old() {
            cmd.env("TZ", "UTC").args(["-t", "200001010000.00"]);
        }
        let status = cmd.arg(path).status().map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(format!("touch -h {} failed", path.display()));
        }
        return Ok(());
    }
    File::open(path)
        .and_then(|f| f.set_times(FileTimes::new().set_modified(time)))
        .map_err(|e| format!("set mtime {}: {e}", path.display()))
}

/// Trust provenance only from the actual restored key and an ancestor commit. Cold restores
/// perform no writes. Never rewrite provenance here: it describes successful cached outputs.
pub fn restore(root: &Path, key: &str) -> Result<(), String> {
    let state = match fs::read_to_string(root.join(STATE)) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return cold(key, "no cache provenance")
        }
        Err(e) => return Err(e.to_string()),
    };
    let lines: Vec<_> = state.lines().collect();
    let [version, cached_key, commit] = lines.as_slice() else {
        return cold(key, "unknown provenance format");
    };
    if *version != VERSION || key.is_empty() || *cached_key != key {
        return cold(key, "cache key or provenance version differs");
    }
    if !matches!(commit.len(), 40 | 64) || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return cold(key, "unknown cache commit");
    }
    if output(root, &["merge-base", "--is-ancestor", commit, "HEAD"]).is_err() {
        return cold(key, "cache commit is unknown or not in HEAD history");
    }
    clean(root)?;
    let files = paths(&output(root, &["ls-files", "-z"])?)?;
    // --no-renames returns both the removed and added names, including paths no longer on disk.
    let changed = paths(&output(
        root,
        &[
            "diff",
            "--name-only",
            "--no-renames",
            "-z",
            commit,
            "HEAD",
            "--",
        ],
    )?)?;
    let dirs = checkout_dirs(root)?;
    for path in &files {
        timestamp(&root.join(path), old())?;
    }
    // Bottom-up, including the checkout root; never visit .git or cached build products.
    for dir in dirs.iter().rev() {
        timestamp(&root.join(dir), old())?;
    }
    let now = SystemTime::now();
    let mut changed_dirs = BTreeSet::new();
    for path in &changed {
        ancestors(path, &mut changed_dirs);
        match fs::symlink_metadata(root.join(path)) {
            Ok(_) => timestamp(&root.join(path), now)?,
            // A deleted path's former directory may itself have become a file in HEAD.
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    for dir in changed_dirs.iter().rev() {
        if root.join(dir).is_dir() {
            timestamp(&root.join(dir), now)?;
        }
    }
    super::timings::cache(key, &format!("trusted: ancestor {commit}"))?;
    println!(
        "source mtimes: cache {commit}, HEAD {}; {} tracked files and {} directories normalized; {} changed paths",
        head(root)?,
        files.len(),
        dirs.len(),
        changed.len()
    );
    Ok(())
}

#[cfg(test)]
#[path = "mtimes_tests.rs"]
mod tests;
