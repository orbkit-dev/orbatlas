// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the tests read of ps4-abi: its committed files at [`COMMIT`] (or another commit), read with
//! git from the checkout at `$ORBATLAS_PS4_ABI` (default `$HOME/src/orbis-ports/ps4-abi`), every
//! GIT_* variable cleared. Nothing of that data is copied into this repository. ⚠ A missing
//! checkout is a failure, never a skip.
#![allow(dead_code)]

use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

/// ps4-abi's data commit (2026-09-30) whose measured/ the ingest is held to.
pub const COMMIT: &str = "b2e04c4";

pub fn ps4_abi() -> PathBuf {
    std::env::var_os("ORBATLAS_PS4_ABI").map_or_else(
        || PathBuf::from(std::env::var("HOME").expect("HOME")).join("src/orbis-ports/ps4-abi"),
        PathBuf::from,
    )
}

/// `git <args>` in the ps4-abi checkout.
pub fn git(args: &[&str]) -> Vec<u8> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(ps4_abi()).args(args);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(k);
        }
    }
    let out = cmd
        .output()
        .expect("git runs: a missing git is a failure, never a skip");
    assert!(
        out.status.success(),
        "git {args:?} in {}: {}",
        ps4_abi().display(),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

/// Every file under `dir` at [`COMMIT`].
pub fn listed(dir: &str) -> Vec<String> {
    String::from_utf8(git(&["ls-tree", "-r", "--name-only", COMMIT, "--", dir]))
        .expect("utf-8")
        .lines()
        .map(str::to_string)
        .collect()
}

/// The file at `path` at [`COMMIT`].
pub fn committed(path: &str) -> String {
    String::from_utf8(git(&["show", &format!("{COMMIT}:{path}")])).expect("utf-8")
}

pub fn committed_json(path: &str) -> Value {
    serde_json::from_str(&committed(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// ps4-abi's hardware/, measured/ and external/ps4libdoc at [`COMMIT`], unpacked once into the
/// temporary directory (by `git archive`, into a directory of this process's that is then renamed,
/// so two test processes never see half of it) and reused: they are what a commit holds and never
/// change.
pub fn checkout() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("atlas-measure-ps4-abi-{COMMIT}"));
        if dir.join("complete").exists() {
            return dir;
        }
        let part = std::env::temp_dir().join(format!(
            "atlas-measure-ps4-abi-{COMMIT}.{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&part);
        std::fs::create_dir_all(&part).expect("mkdir");
        let tar = part.join("committed.tar");
        std::fs::write(
            &tar,
            git(&[
                "archive",
                "--format=tar",
                COMMIT,
                "hardware",
                "measured",
                "external/ps4libdoc",
            ]),
        )
        .expect("write the archive");
        let status = Command::new("tar")
            .arg("-xf")
            .arg(&tar)
            .arg("-C")
            .arg(&part)
            .status()
            .expect("tar runs");
        assert!(status.success(), "tar");
        std::fs::remove_file(&tar).expect("rm");
        std::fs::write(part.join("complete"), COMMIT).expect("write");
        if std::fs::rename(&part, &dir).is_err() {
            // Another process got there first; its copy is the same commit.
            let _ = std::fs::remove_dir_all(&part);
        }
        assert!(dir.join("complete").exists(), "{}", dir.display());
        dir
    })
    .clone()
}
