// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the tests pass atlas-generate as its inputs: the pinned FreeBSD trees, clang and mandoc from
//! atlas-testkit (decision-2), and ps4-abi's committed data at [`COMMIT`], read with `git cat-file`
//! from the ps4-abi checkout at `$ORBATLAS_PS4_ABI` (default `$HOME/src/orbis-ports/ps4-abi`), every
//! GIT_* variable cleared, into a scratch directory. Nothing of that data is copied into this
//! repository. ⚠ A missing input is a failure, never a skip.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use atlas_external::Tree;
use atlas_generate::Pinned;
use atlas_testkit::pins::Pins;

/// ps4-abi's data commit (2026-09-30) whose outputs the generator is held to.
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

/// The pinned inputs, located once.
pub fn pinned() -> &'static Pinned {
    static PINNED: OnceLock<Pinned> = OnceLock::new();
    PINNED.get_or_init(|| {
        Pinned::new(
            trees(),
            atlas_testkit::pins::llvm_bin().unwrap_or_else(|e| panic!("{e}")),
            atlas_testkit::pins::mandoc().unwrap_or_else(|e| panic!("{e}")),
        )
    })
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

/// Each of `paths` at [`COMMIT`], by its path, as bytes.
pub fn committed_files(paths: &[String]) -> BTreeMap<String, Vec<u8>> {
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

/// Every committed file under `dir` at [`COMMIT`], by its path relative to `dir`, as text.
pub fn committed_under(dir: &str) -> BTreeMap<String, String> {
    let prefix = format!("{dir}/");
    committed_files(&listed(dir))
        .into_iter()
        .map(|(p, b)| {
            (
                p.strip_prefix(&prefix).unwrap_or(&p).to_string(),
                String::from_utf8(b).expect("UTF-8"),
            )
        })
        .collect()
}

/// A scratch directory, removed when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "atlas-generate-{name}-{}-{}",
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

/// The trees of ps4-abi's data the generator reads (measured/, names/, external/, hardware/) at
/// [`COMMIT`], laid out in a scratch directory as in ps4-abi's repository.
pub fn data() -> Scratch {
    let scratch = Scratch::new("data");
    let mut paths = Vec::new();
    for dir in ["measured", "names", "external", "hardware"] {
        paths.extend(listed(dir));
    }
    write_all(&scratch.0, committed_files(&paths));
    scratch
}

/// Each of `files` (path → bytes) under `root`.
pub fn write_all(root: &Path, files: BTreeMap<String, Vec<u8>>) {
    for (path, bytes) in files {
        let to = root.join(&path);
        std::fs::create_dir_all(to.parent().expect("a parent")).expect("mkdir");
        std::fs::write(&to, bytes).expect("written");
    }
}

/// Every file under `dir`, at any depth, by its `/`-separated path relative to `dir`.
pub fn files_under(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(at) = pending.pop() {
        for entry in std::fs::read_dir(&at).expect("a directory").flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let relative = path
                .strip_prefix(dir)
                .expect("under dir")
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            out.insert(relative, std::fs::read(&path).expect("read"));
        }
    }
    out
}

/// The paths where `ours` and `theirs` differ: a file in one only, or different bytes.
pub fn differing<V: PartialEq>(
    ours: &BTreeMap<String, V>,
    theirs: &BTreeMap<String, V>,
) -> Vec<String> {
    let mut out: Vec<String> = ours
        .iter()
        .filter(|(p, v)| theirs.get(*p) != Some(v))
        .map(|(p, _)| format!("{p}: not ps4-abi's"))
        .collect();
    out.extend(
        theirs
            .keys()
            .filter(|p| !ours.contains_key(*p))
            .map(|p| format!("{p}: ps4-abi's only")),
    );
    out
}

/// ps4-abi's repository at [`COMMIT`] as far as the tests read it — its data (measured/, names/,
/// external/, hardware/, sets/), its outputs (include/, man/) and its test inputs
/// (abi-core/tests/synthetic/) — extracted once into the temporary directory, under a name that
/// holds the commit, and shared by every test after. What ps4-abi's tests read at its root, these
/// read here. ⚠ Read only: a test that changes a file copies it into a [`Scratch`] first.
pub fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("atlas-generate-ps4-abi-{COMMIT}"));
        if dir.join(".complete").is_file() {
            return dir;
        }
        let building = std::env::temp_dir().join(format!(
            "atlas-generate-ps4-abi-{COMMIT}.{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&building).ok();
        let mut paths = Vec::new();
        for d in [
            "measured",
            "names",
            "external",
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

/// Every contradiction of `names` with `measured`, as `ps4-abi check` found them: the pinned trees
/// looked up, no console run and no corpus beside.
pub fn check(
    names: &serde_json::Map<String, serde_json::Value>,
    measured: &serde_json::Value,
) -> Vec<atlas_choices::names::Fault> {
    atlas_choices::names::check_all(names, Some(measured), None, &[], pinned().headers())
}

/// What `ps4-abi check` says of `names`, with the progress checklist assessing what an entry marked
/// ready still misses, as ps4-abi's `names::report` did.
pub fn report(
    names: &serde_json::Map<String, serde_json::Value>,
    measured: Option<&serde_json::Value>,
    hardware: Option<&serde_json::Value>,
    corpora: &[serde_json::Value],
) -> atlas_choices::names::Report {
    let families = atlas_generate::progress::FamiliesOf(pinned().headers());
    atlas_choices::names::report_all(
        names,
        measured,
        hardware,
        corpora,
        pinned().headers(),
        &atlas_generate::progress::Checklist {
            families: &families,
        },
    )
}
