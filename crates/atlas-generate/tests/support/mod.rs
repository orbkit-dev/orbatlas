// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the tests pass atlas-generate as its inputs: the pinned FreeBSD trees, clang and mandoc from
//! atlas-testkit (decision-2), and the reference data (atlas_testkit::reference). ⚠ A missing input
//! is a failure, never a skip.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_external::Tree;
use atlas_generate::Pinned;
use atlas_testkit::pins::Pins;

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

/// Every file under `dir` at the reference commit, by its path relative to `dir`, as text.
pub fn committed_under(dir: &str) -> BTreeMap<String, String> {
    atlas_testkit::reference::under(dir)
        .into_iter()
        .map(|(p, b)| (p, String::from_utf8(b).expect("UTF-8")))
        .collect()
}

/// [`committed_under`], every file as orbatlas writes it: decision-11's rename
/// (atlas_testkit::rename), and nothing else.
pub fn renamed_under(dir: &str) -> BTreeMap<String, String> {
    committed_under(dir)
        .into_iter()
        .map(|(p, t)| (p, atlas_testkit::rename::renamed_output(&t)))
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

/// The trees of the reference data the generator reads (measured/, names/, external/, hardware/),
/// copied from [`root`] into a scratch directory, laid out as in the reference repository.
pub fn data() -> Scratch {
    let scratch = Scratch::new("data");
    for dir in ["measured", "names", "external", "hardware"] {
        let files = files_under(&root().join(dir))
            .into_iter()
            .map(|(p, b)| (format!("{dir}/{p}"), b))
            .collect();
        write_all(&scratch.0, files);
    }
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

/// The reference data's directories, extracted once (atlas_testkit::reference::root). ⚠ Read
/// only: a test that changes a file copies it into a [`Scratch`] first.
pub fn root() -> &'static Path {
    atlas_testkit::reference::root()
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
    let families = atlas_choices::names::FamiliesOf(pinned().headers());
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
