// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The reference data every crate's tests read (decision-22): a data repository's committed files
//! at the commit its clone's HEAD is when a test binary first asks (orbdata's; its clone at
//! `[reference] path` under `$HOME`, or `$ORBATLAS_REFERENCE`), read with git from the object
//! store, never from the working tree, every GIT_* variable cleared ([`crate::git`]). No commit is
//! pinned: what the tests hold the data to are rules over all of it (check passes, every file reads
//! in the schemas, generation succeeds), never a recording of it. Nothing of it is copied into this
//! repository. ⚠ A missing clone, or one without a commit, is a failure, never a skip.
//!
//! [`root`] is the one extraction of its data directories, shared by every test binary; the other
//! readers ask git for single files.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::pins::{Cache, Pins};

/// The data directories [`root`] holds, those of them the commit has. A data repository holds no
/// outputs (include/, man/ and the site are orbabi's): a test that needs them generates them.
pub const DATA: &[&str] = &[
    "measured",
    "names",
    "external",
    "annotations",
    "hardware",
    "sets",
];

struct Head {
    dir: PathBuf,
    commit: String,
}

fn head() -> &'static Head {
    static HEAD: OnceLock<Head> = OnceLock::new();
    HEAD.get_or_init(|| {
        let pins = Pins::workspace().unwrap_or_else(|e| panic!("{e}"));
        let cache = Cache::from_env().unwrap_or_else(|e| panic!("{e}"));
        let dir = cache.reference(&pins.reference);
        assert!(
            dir.join(".git").exists(),
            "{}: no clone of {} ({}); clone it there or set ORBATLAS_REFERENCE to one",
            dir.display(),
            pins.reference.repository,
            pins.reference.source,
        );
        let commit = head_of(&dir).unwrap_or_else(|e| panic!("{e}"));
        Head { dir, commit }
    })
}

/// The commit the HEAD of the clone at `dir` is, 40 digits, as git resolves it: what the readers
/// read, whatever the working tree holds. A directory with no commit is an `Err`.
pub fn head_of(dir: &Path) -> Result<String, String> {
    let out = crate::git::git()
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--verify", "HEAD^{commit}"])
        .output()
        .map_err(|e| format!("git: {e} (a missing git is a failure, never a skip)"))?;
    let commit = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(commit)
    } else {
        Err(format!(
            "{}: no commit at HEAD ({})",
            dir.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// The clone the reference is read from.
pub fn dir() -> &'static Path {
    &head().dir
}

/// The commit the clone's HEAD was when this test binary first asked, 40 digits: every reader
/// reads this commit, so a commit made during a run is seen by the next run.
pub fn commit() -> &'static str {
    &head().commit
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
