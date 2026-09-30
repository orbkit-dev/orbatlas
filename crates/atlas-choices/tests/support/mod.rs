// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the tests pass atlas-choices as its inputs: the pinned FreeBSD trees and clang from
//! atlas-testkit (decision-2); the reference data's names/ and measured/ are read with
//! atlas_testkit::reference. ⚠ A missing input is a failure, never a skip.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use atlas_choices::headers::PinnedHeaders;
use atlas_choices::names::{self, Fault, NotAssessed, Report};
use atlas_external::Tree;
use atlas_testkit::pins::Pins;
use serde_json::{Map, Value};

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
/// ([`atlas_external::ps4libdoc::known_names_of`]), over the reference data's external/ps4libdoc.
pub fn known_names(
    library: &str,
    measured: &Value,
) -> BTreeMap<String, atlas_external::ps4libdoc::Known> {
    let dir = atlas_testkit::reference::root().join("external/ps4libdoc");
    atlas_external::ps4libdoc::known_names_of(library, measured, &dir)
        .unwrap_or_else(|e| panic!("{e}"))
}
