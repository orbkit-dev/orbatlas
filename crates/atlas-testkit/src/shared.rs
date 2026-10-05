// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a test makes once and every test binary after reads (ATL-26): a directory named by a key,
//! made under a lock by the first binary that needs it and only read after. The key is what made it:
//! the inputs (the reference commit, say) and the code that made it ([`code_digest`]), so a change
//! to either is a new directory, made again, and a directory is never stale. ⚠ Read only: a test
//! that changes a file copies it first.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The files of the workspace any code's result may depend on besides its crates' own: the locked
/// versions of the crates from crates.io, the pinned inputs (LLVM, mandoc, the FreeBSD trees) and
/// the compiler.
pub const WORKSPACE_FILES: &[&str] = &["Cargo.lock", "pins.toml", "rust-toolchain.toml"];

/// The directories of a crate that are not its code: a crate's tests change no output of it.
const NOT_CODE: &[&str] = &["tests", "benches", "examples", "target"];

/// The sha256 of the code of the crate at `krate` and of every crate of ours it depends on, at any
/// depth (each `path` dependency of `[dependencies]` and `[build-dependencies]`, never of
/// `[dev-dependencies]`): every file of each crate but its tests, each by its path relative to
/// `workspace`; then the [`WORKSPACE_FILES`] and each of `extra`. One byte changed in any of them is
/// another digest. A missing file named is a failure, never a skip.
pub fn code_digest(workspace: &Path, krate: &Path, extra: &[&Path]) -> String {
    let mut files = BTreeMap::new();
    for dir in crate_closure(krate) {
        files_of(workspace, &dir, &dir, &mut files);
    }
    for f in WORKSPACE_FILES
        .iter()
        .map(|f| workspace.join(f))
        .chain(extra.iter().map(|p| p.to_path_buf()))
    {
        let bytes = std::fs::read(&f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        files.insert(relative(workspace, &f), bytes);
    }
    let listing: String = files
        .iter()
        .map(|(p, b)| format!("{}  {p}\n", crate::sha256(b)))
        .collect();
    crate::sha256(listing.as_bytes())
}

/// `krate` and every crate it depends on by `path`, each once, as canonical directories.
fn crate_closure(krate: &Path) -> Vec<PathBuf> {
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut pending = vec![krate
        .canonicalize()
        .unwrap_or_else(|e| panic!("{}: {e}", krate.display()))];
    while let Some(dir) = pending.pop() {
        if seen.contains(&dir) {
            continue;
        }
        let manifest = dir.join("Cargo.toml");
        let text = std::fs::read_to_string(&manifest)
            .unwrap_or_else(|e| panic!("{}: {e}", manifest.display()));
        let table: toml::Table = text
            .parse()
            .unwrap_or_else(|e| panic!("{}: {e}", manifest.display()));
        for section in ["dependencies", "build-dependencies"] {
            let Some(deps) = table.get(section).and_then(|d| d.as_table()) else {
                continue;
            };
            for dep in deps.values() {
                if let Some(path) = dep.get("path").and_then(|p| p.as_str()) {
                    let to = dir.join(path);
                    pending.push(
                        to.canonicalize()
                            .unwrap_or_else(|e| panic!("{}: {e}", to.display())),
                    );
                }
            }
        }
        seen.push(dir);
    }
    seen.sort();
    seen
}

/// Every file under `dir` but [`NOT_CODE`] directly under `krate`, by its path relative to
/// `workspace`.
fn files_of(workspace: &Path, krate: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            let top = dir == krate
                && NOT_CODE
                    .iter()
                    .any(|n| path.file_name().is_some_and(|f| f == *n));
            if !top {
                files_of(workspace, krate, &path, out);
            }
            continue;
        }
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        out.insert(relative(workspace, &path), bytes);
    }
}

fn relative(workspace: &Path, path: &Path) -> String {
    let workspace = workspace.canonicalize().unwrap_or(workspace.to_path_buf());
    let path = path.canonicalize().unwrap_or(path.to_path_buf());
    path.strip_prefix(&workspace)
        .unwrap_or(&path)
        .to_string_lossy()
        .into_owned()
}

/// The directory `<parent>/<prefix>-<key>`, made by `build` (handed an empty directory) when no
/// directory of that key is complete, under a lock, so of the test binaries that need it at once one
/// builds and the others wait and read; each after reads what the first made. A build that panics
/// leaves nothing complete, and the next one builds again. `key` is a digest of everything the
/// directory's contents depend on.
pub fn dir(parent: &Path, prefix: &str, key: &str, build: impl FnOnce(&Path)) -> PathBuf {
    let name = format!("{prefix}-{}", &key[..key.len().min(32)]);
    let dir = parent.join(&name);
    let complete = dir.join(".complete");
    if complete.is_file() {
        return dir;
    }
    std::fs::create_dir_all(parent).unwrap_or_else(|e| panic!("{}: {e}", parent.display()));
    let lock = std::fs::File::create(parent.join(format!("{name}.lock"))).expect("the lock file");
    lock.lock().expect("the lock");
    if !complete.is_file() {
        let part = parent.join(format!("{name}.{}", std::process::id()));
        std::fs::remove_dir_all(&part).ok();
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&part).expect("mkdir");
        build(&part);
        std::fs::write(part.join(".complete"), key).expect("written");
        std::fs::rename(&part, &dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    }
    lock.unlock().expect("unlocked");
    assert!(complete.is_file(), "{}", dir.display());
    dir
}
