// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The reference data every crate's tests hold orbatlas's outputs to: a data repository's committed
//! files at the commit pins.toml's `[reference]` pins (today ps4-abi's b2e04c4), read with git from
//! its clone (`[reference] path` under `$HOME`, or `$ORBATLAS_REFERENCE`), never from its working
//! tree, every GIT_* variable cleared ([`crate::git`]). Nothing of it is copied into this
//! repository. ⚠ A missing clone or commit is a failure, never a skip.
//!
//! [`root`] is the one extraction of its data directories, shared by every test binary; the other
//! readers ask git for single files.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::pins::{Cache, Pins};

/// The data directories [`root`] holds, those of them the commit has.
pub const DATA: &[&str] = &[
    "measured",
    "names",
    "external",
    "annotations",
    "hardware",
    "sets",
    "include",
    "man",
];

struct Pinned {
    dir: PathBuf,
    commit: String,
}

fn pinned() -> &'static Pinned {
    static PINNED: OnceLock<Pinned> = OnceLock::new();
    PINNED.get_or_init(|| {
        let pins = Pins::workspace().unwrap_or_else(|e| panic!("{e}"));
        let cache = Cache::from_env().unwrap_or_else(|e| panic!("{e}"));
        let dir = cache.reference(&pins.reference);
        assert!(
            dir.join(".git").exists(),
            "{}: no clone of {}; clone it there or set ORBATLAS_REFERENCE to one holding {}",
            dir.display(),
            pins.reference.repository,
            pins.reference.commit
        );
        Pinned {
            dir,
            commit: pins.reference.commit,
        }
    })
}

/// The clone the reference is read from.
pub fn dir() -> &'static Path {
    &pinned().dir
}

/// The pinned commit, 40 digits.
pub fn commit() -> &'static str {
    &pinned().commit
}

fn command() -> Command {
    let mut c = crate::git::git();
    c.arg("-C").arg(dir());
    c
}

/// `git <args>` in the clone: its output, or `None` where git refuses (a path the commit does not
/// hold).
pub fn try_git(args: &[&str]) -> Option<Vec<u8>> {
    let out = command()
        .args(args)
        .output()
        .expect("git runs: a missing git is a failure, never a skip");
    out.status.success().then_some(out.stdout)
}

/// `git <args>` in the clone; its output. A refusal fails the test.
pub fn git(args: &[&str]) -> Vec<u8> {
    let out = command()
        .args(args)
        .output()
        .expect("git runs: a missing git is a failure, never a skip");
    assert!(
        out.status.success(),
        "git {} in {}: {} (does it hold {}?)",
        args.join(" "),
        dir().display(),
        String::from_utf8_lossy(&out.stderr).trim(),
        commit()
    );
    out.stdout
}

/// The paths under `dir` at the commit, relative to the repository.
pub fn listed(dir: &str) -> Vec<String> {
    String::from_utf8(git(&["ls-tree", "-r", "--name-only", commit(), "--", dir]))
        .expect("UTF-8")
        .lines()
        .map(str::to_string)
        .collect()
}

/// Each of `paths` at the commit, by its path, as bytes.
pub fn files(paths: &[String]) -> BTreeMap<String, Vec<u8>> {
    let mut child = command()
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("git cat-file");
    let mut stdin = child.stdin.take().expect("stdin");
    let input: String = paths
        .iter()
        .map(|p| format!("{}:{p}\n", commit()))
        .collect();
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
            .unwrap_or_else(|| panic!("{p} at {}: {header}", commit()));
        let mut body = vec![0u8; size + 1];
        reader.read_exact(&mut body).expect("the blob");
        body.pop();
        out.insert(p.clone(), body);
    }
    writer.join().expect("writer").expect("written");
    assert!(child.wait().expect("git exits").success());
    out
}

/// Each of `paths` at the commit, by its path, as text.
pub fn texts(paths: &[String]) -> BTreeMap<String, String> {
    files(paths)
        .into_iter()
        .map(|(p, b)| {
            let t = String::from_utf8(b).unwrap_or_else(|e| panic!("{p}: {e}"));
            (p, t)
        })
        .collect()
}

/// The file at `path` at the commit, or `None` where the commit has none.
pub fn file(path: &str) -> Option<Vec<u8>> {
    try_git(&["show", &format!("{}:{path}", commit())])
}

/// The text file at `path` at the commit. A missing one fails the test.
pub fn text(path: &str) -> String {
    let bytes = file(path).unwrap_or_else(|| panic!("{path}: not at {}", commit()));
    String::from_utf8(bytes).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The JSON file at `path` at the commit. A missing or malformed one fails the test.
pub fn json(path: &str) -> serde_json::Value {
    serde_json::from_str(&text(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Every file under `dir` at the commit, by its path relative to `dir`.
pub fn under(dir: &str) -> BTreeMap<String, Vec<u8>> {
    let prefix = format!("{dir}/");
    let paths = listed(dir);
    assert!(!paths.is_empty(), "{dir} at {} holds nothing", commit());
    files(&paths)
        .into_iter()
        .map(|(p, b)| (p.strip_prefix(&prefix).unwrap_or(&p).to_string(), b))
        .collect()
}

/// The commit's [`DATA`] directories, extracted once (blob by blob, as [`files`] reads them, into a
/// directory of this process's that is then renamed, so no test sees half of it) into the temporary directory under a
/// name that holds the commit, and shared by every test binary after. ⚠ Read only: a test that
/// changes a file copies it into a scratch directory first.
pub fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("orbatlas-reference-{}", commit()));
        if dir.join(".complete").is_file() {
            return dir;
        }
        let part = std::env::temp_dir().join(format!(
            "orbatlas-reference-{}.{}",
            commit(),
            std::process::id()
        ));
        std::fs::remove_dir_all(&part).ok();
        std::fs::create_dir_all(&part).expect("mkdir");
        let paths: Vec<String> = DATA.iter().flat_map(|d| listed(d)).collect();
        for (path, bytes) in files(&paths) {
            let to = part.join(&path);
            std::fs::create_dir_all(to.parent().expect("a parent")).expect("mkdir");
            std::fs::write(&to, bytes).expect("written");
        }
        std::fs::write(part.join(".complete"), commit()).expect("written");
        // Another test binary may have finished first: its copy is the same commit's.
        if std::fs::rename(&part, &dir).is_err() {
            std::fs::remove_dir_all(&part).ok();
        }
        assert!(dir.join(".complete").is_file(), "{}", dir.display());
        dir
    })
}

/// The reference's hardware/ as orbdata holds it, its console's user id masked (decision-14,
/// [`crate::mask`]), made once per test binary in its own directory; and each klog the mask changed,
/// as `(sha256 before, sha256 after)`, for [`crate::mask::measured`].
pub fn masked_hardware() -> &'static (PathBuf, Vec<(String, String)>) {
    static MASKED: OnceLock<(PathBuf, Vec<(String, String)>)> = OnceLock::new();
    MASKED.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("orbatlas-reference-masked-{}", commit()));
        let read = |dir: &Path| -> Option<Vec<(String, String)>> {
            let text = std::fs::read_to_string(dir.join(".complete")).ok()?;
            Some(
                text.lines()
                    .filter_map(|l| l.split_once(' '))
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .collect(),
            )
        };
        if let Some(shas) = read(&dir) {
            return (dir, shas);
        }
        let part = std::env::temp_dir().join(format!(
            "orbatlas-reference-masked-{}.{}",
            commit(),
            std::process::id()
        ));
        std::fs::remove_dir_all(&part).ok();
        let shas = crate::mask::hardware(&root().join("hardware"), &part, &|b| crate::sha256(b))
            .unwrap_or_else(|e| panic!("{}: {e}", part.display()));
        let listed: String = shas.iter().map(|(a, b)| format!("{a} {b}\n")).collect();
        std::fs::write(part.join(".complete"), listed).expect("written");
        // Another test binary may have finished first: its copy is the same.
        if std::fs::rename(&part, &dir).is_err() {
            std::fs::remove_dir_all(&part).ok();
        }
        let shas = read(&dir).unwrap_or_else(|| panic!("{}", dir.display()));
        (dir, shas)
    })
}

/// The reference's `measured/hardware/<name>` as the masked runs give it ([`crate::mask::measured`]).
pub fn masked_measured_hardware(name: &str) -> String {
    let path = root().join("measured/hardware").join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    crate::mask::measured(&text, &masked_hardware().1)
}
