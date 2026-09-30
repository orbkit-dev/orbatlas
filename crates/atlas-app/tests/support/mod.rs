// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What atlas-app's tests read: the pinned tools from atlas-testkit (decision-2), SCE modules built
//! from the synthetic C ([`sce_module`]), and ps4-abi's committed data at [`COMMIT`] — measured/,
//! names/, external/, annotations/, hardware/, sets/, include/, man/ and abi-core's synthetic test
//! inputs — read with `git cat-file` from the ps4-abi checkout at `$ORBATLAS_PS4_ABI` (default
//! `$HOME/src/orbis-ports/ps4-abi`), every GIT_* variable cleared, into the temporary directory
//! ([`root`]). Nothing of that data is copied into this repository. ⚠ A missing input is a failure,
//! never a skip.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use atlas_app::settings::Settings;
use atlas_project::pins::{Cache, Pins};

/// The synthetic modules, built by the pinned LLVM (ps4-abi's abi-core/tests/support/sce_module.rs).
#[allow(unused_imports)]
pub use atlas_testkit::sce as sce_module;

/// ps4-abi's data commit (2026-09-30) the session's tests were written against.
pub const COMMIT: &str = "b2e04c4";

/// The pinned tools, located as the application locates them, from the workspace's pins.toml.
pub fn settings() -> Settings {
    static SETTINGS: OnceLock<Settings> = OnceLock::new();
    SETTINGS
        .get_or_init(|| {
            let pins = Pins::workspace().unwrap_or_else(|e| panic!("{e}"));
            let cache = Cache::from_env().unwrap_or_else(|e| panic!("{e}"));
            Settings::from_pins(&pins, &cache).unwrap_or_else(|e| panic!("{e}"))
        })
        .clone()
}

/// ps4-abi's `abi_core::pins`, as its tests called it, over [`settings`]. The path each takes
/// (ps4-abi's pins.toml) is not read: the pins are this workspace's.
pub mod pins {
    use std::path::{Path, PathBuf};

    use atlas_decomp::decomp::Decomp;
    use atlas_external::Tree;

    pub fn read_freebsd(_: &Path) -> Result<Vec<Tree>, String> {
        Ok(super::settings().trees)
    }

    pub fn llvm_bin(_: &Path) -> Result<PathBuf, String> {
        Ok(super::settings().bin)
    }

    pub fn ghidra(_: &Path) -> Result<Decomp, String> {
        Ok(super::settings().decomp)
    }

    pub fn mandoc(_: &Path) -> Result<PathBuf, String> {
        Ok(super::settings().mandoc)
    }

    /// The pinned tree whose commit starts with `commit`, twelve digits or more.
    pub fn freebsd_at(_: &Path, commit: &str) -> Result<Tree, String> {
        super::settings()
            .trees
            .into_iter()
            .find(|t| t.commit.starts_with(commit) && commit.len() >= 12)
            .ok_or_else(|| format!("no FreeBSD tree pinned at {commit}"))
    }
}

// --- ps4-abi's committed data -----------------------------------------------------------------------

pub fn ps4_abi() -> PathBuf {
    let dir = std::env::var_os("ORBATLAS_PS4_ABI").map_or_else(
        || PathBuf::from(std::env::var("HOME").expect("HOME")).join("src/orbis-ports/ps4-abi"),
        PathBuf::from,
    );
    assert!(
        dir.join(".git").exists(),
        "{}: no ps4-abi checkout; clone ps4-abi there or set ORBATLAS_PS4_ABI to one holding \
         {COMMIT}",
        dir.display()
    );
    dir
}

fn git() -> Command {
    let mut c = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            c.env_remove(&key);
        }
    }
    c.arg("-C").arg(ps4_abi());
    c
}

fn git_out(args: &[&str]) -> String {
    let out = git().args(args).output().expect("git runs");
    assert!(
        out.status.success(),
        "git {}: {} (does the ps4-abi checkout hold {COMMIT}?)",
        args.join(" "),
        String::from_utf8_lossy(&out.stderr).trim()
    );
    String::from_utf8(out.stdout).expect("UTF-8")
}

/// The paths under `dir` at [`COMMIT`], relative to the repository.
fn listed(dir: &str) -> Vec<String> {
    git_out(&["ls-tree", "-r", "--name-only", COMMIT, "--", dir])
        .lines()
        .map(str::to_string)
        .collect()
}

/// Each of `paths` at [`COMMIT`], by its path, as bytes.
fn committed_files(paths: &[String]) -> BTreeMap<String, Vec<u8>> {
    let mut child = git()
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("git cat-file");
    let mut stdin = child.stdin.take().expect("stdin");
    let input: String = paths.iter().map(|p| format!("{COMMIT}:{p}\n")).collect();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let mut reader = BufReader::new(child.stdout.take().expect("stdout"));
    let mut out = BTreeMap::new();
    for p in paths {
        let mut header = String::new();
        reader.read_line(&mut header).expect("a header");
        let size: usize = header
            .split_whitespace()
            .nth(2)
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| panic!("{p} at {COMMIT}: {header}"));
        let mut body = vec![0u8; size + 1];
        reader.read_exact(&mut body).expect("the blob");
        body.pop();
        out.insert(p.clone(), body);
    }
    writer.join().expect("writer").expect("written");
    assert!(child.wait().expect("git exits").success());
    out
}

fn write_all(root: &Path, files: BTreeMap<String, Vec<u8>>) {
    for (path, bytes) in files {
        let to = root.join(&path);
        std::fs::create_dir_all(to.parent().expect("a parent")).expect("mkdir");
        std::fs::write(&to, bytes).expect("written");
    }
}

/// ps4-abi's repository at [`COMMIT`] as far as the session's tests read it, extracted once into
/// the temporary directory under a name that holds the commit, and shared by every test after.
/// What ps4-abi's tests read at its root, these read here. ⚠ Read only: a test that changes a file
/// copies it into a scratch directory first.
pub fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("atlas-app-ps4-abi-{COMMIT}"));
        if dir.join(".complete").is_file() {
            return dir;
        }
        let building =
            std::env::temp_dir().join(format!("atlas-app-ps4-abi-{COMMIT}.{}", std::process::id()));
        std::fs::remove_dir_all(&building).ok();
        let mut paths = Vec::new();
        for d in [
            "measured",
            "names",
            "external",
            "annotations",
            "hardware",
            "sets",
            "include",
            "man",
            "abi-core/tests/synthetic",
        ] {
            paths.extend(listed(d));
        }
        write_all(&building, committed_files(&paths));
        std::fs::write(building.join(".complete"), COMMIT).expect("written");
        // Another test binary may have finished first: its copy is the same commit's.
        if std::fs::rename(&building, &dir).is_err() {
            std::fs::remove_dir_all(&building).ok();
        }
        assert!(dir.join(".complete").is_file(), "{}", dir.display());
        dir
    })
}
