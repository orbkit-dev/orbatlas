// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-35, and architecture.md's layers: atlas-app has no front-end, terminal or HTTP
//! dependency, directly or through anything it depends on, so a front end depends on it and never
//! the reverse. Read from Cargo.lock, whose closure is what cargo builds. The control: the same
//! lock with atlas-choices made to depend on egui shows it in atlas-app's closure.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// Crates that draw a terminal or speak HTTP.
const FRONT_END: &[&str] = &[
    "egui",
    "eframe",
    "atlas-ui",
    "ratatui",
    "crossterm",
    "termion",
    "tiny_http",
    "hyper",
    "axum",
    "tokio",
    "reqwest",
    "ureq",
];

/// Cargo.lock's text.
fn lock_text() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock");
    std::fs::read_to_string(&path).expect("Cargo.lock")
}

/// A lock's text as package → the packages it depends on, by name.
fn lock(text: &str) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for block in text.split("[[package]]").skip(1) {
        let mut name = String::new();
        let mut deps = Vec::new();
        let mut in_deps = false;
        for line in block.lines().map(str::trim) {
            if let Some(n) = line.strip_prefix("name = ") {
                name = n.trim_matches('"').to_string();
            } else if line.starts_with("dependencies = [") {
                in_deps = true;
            } else if in_deps && line == "]" {
                in_deps = false;
            } else if in_deps {
                let dep = line.trim_end_matches(',').trim_matches('"');
                deps.push(dep.split(' ').next().unwrap_or(dep).to_string());
            }
        }
        out.entry(name).or_insert_with(Vec::new).extend(deps);
    }
    out
}

/// Every package `root` depends on, itself excluded, through any path.
fn closure(lock: &BTreeMap<String, Vec<String>>, root: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![root.to_string()];
    while let Some(p) = todo.pop() {
        for d in lock.get(&p).into_iter().flatten() {
            if seen.insert(d.clone()) {
                todo.push(d.clone());
            }
        }
    }
    seen
}

fn front_end_in(closure: &BTreeSet<String>) -> Vec<&'static str> {
    FRONT_END
        .iter()
        .copied()
        .filter(|c| closure.contains(*c))
        .collect()
}

#[test]
fn atlas_app_depends_on_no_front_end_terminal_or_http_crate() {
    let read = lock(&lock_text());
    let session = closure(&read, "atlas-app");
    assert!(
        session.contains("atlas-choices"),
        "the lock was not read: {session:?}"
    );
    assert_eq!(Vec::<&str>::new(), front_end_in(&session));
    // The control: atlas-choices made to depend on egui, two steps from atlas-app.
    let planted = lock_text().replacen(
        "name = \"atlas-choices\"\nversion = \"0.1.0\"\ndependencies = [\n",
        "name = \"atlas-choices\"\nversion = \"0.1.0\"\ndependencies = [\n \"egui\",\n",
        1,
    );
    let planted = closure(&lock(&planted), "atlas-app");
    assert!(
        front_end_in(&planted).contains(&"egui"),
        "the check cannot see a front-end crate: {planted:?}"
    );
}
