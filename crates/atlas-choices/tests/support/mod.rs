// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the tests pass atlas-choices as its inputs: the pinned FreeBSD trees and clang from
//! atlas-testkit (decision-2), and ps4-abi's committed names/ and measured/ at [`COMMIT`], read with
//! `git cat-file` from the ps4-abi checkout at `$ORBATLAS_PS4_ABI` (default
//! `$HOME/src/orbis-ports/ps4-abi`), every GIT_* variable cleared. Nothing of that data is copied
//! into this repository. ⚠ A missing input is a failure, never a skip.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use atlas_choices::headers::PinnedHeaders;
use atlas_choices::names::{self, Fault, NotAssessed, Report};
use atlas_external::Tree;
use atlas_testkit::pins::Pins;
use serde_json::{Map, Value};

/// ps4-abi's data commit (2026-09-30) whose names/ and measured/ the checker is held to.
pub const COMMIT: &str = "b2e04c4";

/// Every FreeBSD tree pins.toml pins, in its order, each where bootstrap fetched it.
pub fn trees() -> Vec<Tree> {
    let pins = Pins::workspace().expect("pins.toml");
    assert!(pins.freebsd.len() >= 2, "{:?}", pins.freebsd);
    pins.freebsd
        .iter()
        .map(|t| Tree {
            name: t.name.clone(),
            commit: t.commit.clone(),
            dir: atlas_testkit::pins::freebsd(&t.name).unwrap_or_else(|e| panic!("{e}")),
        })
        .collect()
}

/// The pinned tree whose commit begins with `short`.
pub fn tree(short: &str) -> Tree {
    trees()
        .into_iter()
        .find(|t| t.commit.starts_with(short))
        .unwrap_or_else(|| panic!("pins.toml pins no FreeBSD tree at {short}"))
}

/// The pinned LLVM's `bin`, which holds the clang the headers are read with.
pub fn bin() -> PathBuf {
    atlas_testkit::pins::llvm_bin().unwrap_or_else(|e| panic!("{e}"))
}

/// The pinned trees as the check looks a `freebsd` source up in them, built once.
pub fn headers() -> &'static PinnedHeaders {
    static HEADERS: OnceLock<PinnedHeaders> = OnceLock::new();
    HEADERS.get_or_init(|| PinnedHeaders::new(trees(), bin()))
}

/// Every contradiction of `names` with `measured`, the pinned trees looked up.
pub fn check(names: &Map<String, Value>, measured: &Value) -> Vec<Fault> {
    names::check_all(names, Some(measured), None, &[], headers())
}

/// What the check says of `names` over `measured`, the console's run and the corpora.
pub fn report(
    names: &Map<String, Value>,
    measured: Option<&Value>,
    hardware: Option<&Value>,
    corpora: &[Value],
) -> Report {
    names::report_all(names, measured, hardware, corpora, headers(), &NotAssessed)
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
pub fn listed(dir: &str) -> Vec<String> {
    git_out(&["ls-tree", "-r", "--name-only", COMMIT, "--", dir])
        .lines()
        .map(str::to_string)
        .collect()
}

/// Each of `paths` at [`COMMIT`], by its path.
pub fn committed_files(paths: &[String]) -> BTreeMap<String, String> {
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
        out.insert(p.clone(), String::from_utf8(body).expect("UTF-8"));
    }
    writer.join().expect("writer").expect("written");
    assert!(child.wait().expect("git exits").success());
    out
}

/// One file at [`COMMIT`], by its path in ps4-abi.
pub fn committed(path: &str) -> String {
    committed_files(&[path.to_string()])
        .remove(path)
        .expect("the file")
}

/// A committed JSON file.
pub fn committed_json(path: &str) -> Value {
    serde_json::from_str(&committed(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// A scratch directory, removed when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "atlas-choices-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }

    pub fn join(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// ps4libdoc's names for the NIDs `library` exports, as `measured` measures it
/// ([`atlas_external::ps4libdoc::known_names_of`]), over ps4-abi's external/ps4libdoc at [`COMMIT`]:
/// the module tables of its images and the known names, laid out in a scratch directory.
pub fn known_names(
    library: &str,
    measured: &Value,
) -> BTreeMap<String, atlas_external::ps4libdoc::Known> {
    let scratch = Scratch::new("ps4libdoc");
    let mut paths = vec!["external/ps4libdoc/known-names.json".to_string()];
    let images = std::iter::once(&measured["image"]).chain(
        measured["other_images"]
            .as_object()
            .into_iter()
            .flat_map(|o| o.values()),
    );
    for image in images {
        if let Some(p) = image["source_path"].as_str() {
            paths.push(format!(
                "external/ps4libdoc/{}.json",
                p.trim_start_matches('/')
            ));
        }
    }
    for (path, text) in committed_files(&paths) {
        let to = scratch
            .0
            .join(path.trim_start_matches("external/ps4libdoc/"));
        std::fs::create_dir_all(to.parent().expect("a parent")).expect("mkdir");
        std::fs::write(&to, text).expect("written");
    }
    atlas_external::ps4libdoc::known_names_of(library, measured, &scratch.0)
        .unwrap_or_else(|e| panic!("{e}"))
}
