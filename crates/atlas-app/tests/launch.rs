// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What there is to open (ps4-abi ABI-139, from the TUI's launch): every measured library, whether it has a
//! names file yet, and every set; and a set resolved to the library holding most of it. Each with its
//! control; the scratch trees are the test's own.

mod support;

use std::path::{Path, PathBuf};

use atlas_app::launch::{self, Library};

fn root() -> PathBuf {
    support::root().to_path_buf()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-session-launch-{name}-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("mkdir");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// Every measured library, with or without a names file, and every set. The control: a directory
/// with none of them has nothing to open.
#[test]
fn every_measured_library_and_every_set_is_there_to_open() {
    let scratch = Scratch::new("choices");
    let empty = launch::choices(&scratch.0, &scratch.0.join("sets"));
    assert!(
        empty.libraries.is_empty() && empty.sets.is_empty(),
        "{empty:?}"
    );
    for dir in ["measured", "names", "sets"] {
        std::fs::create_dir_all(scratch.0.join(dir)).expect("mkdir");
    }
    std::fs::write(scratch.0.join("measured/libA.json"), "{}").expect("write");
    std::fs::write(scratch.0.join("measured/libB.json"), "{}").expect("write");
    std::fs::write(scratch.0.join("names/libA.yaml"), "").expect("write");
    std::fs::write(scratch.0.join("sets/first.list"), "").expect("write");
    let listed = launch::choices(&scratch.0, &scratch.0.join("sets"));
    assert_eq!(
        vec![
            Library {
                library: "libA".into(),
                named: true
            },
            Library {
                library: "libB".into(),
                named: false
            }
        ],
        listed.libraries
    );
    assert_eq!(vec!["first"], listed.sets);
}

/// A set opens at the library that exports most of its functions, with every member it resolves to.
/// The control: a set that does not exist is refused.
#[test]
fn a_set_opens_at_the_library_holding_most_of_it() {
    let set = launch::set(&root(), &root().join("sets"), "orbsdk").expect("resolves");
    assert_eq!("libkernel", set.library);
    assert!(set.members.len() > 10, "{}", set.members.len());
    assert!(set.members.iter().any(|(l, _)| l == "libkernel"));
    let most = set
        .members
        .iter()
        .filter(|(l, _)| *l == set.library)
        .count();
    for other in set.members.iter().map(|(l, _)| l) {
        let n = set.members.iter().filter(|(l, _)| l == other).count();
        assert!(n <= most, "{other} holds {n}, more than {most}");
    }
    assert!(launch::set(&root(), &root().join("sets"), "nosuch").is_err());
}

/// ps4-abi ABI-136.4: a library opened by its name in a repository given relative to the working directory
/// shows every path relative to it, so a front end is never answered where the repository lies on
/// the host. The control: the same library opened in the repository by its absolute path shows it,
/// and a library that is not measured is refused before anything is opened.
#[test]
fn a_library_opened_in_a_relative_repository_shows_no_host_path() {
    // The repository (ps4-abi's data, extracted) as a path relative to the working directory: up
    // to the root, then down to it. What is shown outside that given path names no host path.
    let here = std::env::current_dir()
        .expect("a working directory")
        .canonicalize()
        .expect("canonical");
    let absolute = root().canonicalize().expect("root").display().to_string();
    let up = "../".repeat(here.components().count() - 1);
    let rel = format!("{up}{}", absolute.trim_start_matches('/'));
    assert!(Path::new(&rel).is_relative() && Path::new(&rel).join("names").is_dir());
    let shown = |inputs: &launch::Inputs| {
        let wb = launch::open_library("libSceIme", inputs).expect("opens");
        let nid = atlas_shared::nid("sceImeGetPanelSize");
        assert!(wb.marks().rows.iter().any(|r| r.nid == nid), "measured");
        let mut out = vec![wb.version_bar(Some(&nid))];
        out.extend(wb.header_block(&nid));
        out.join("\n")
    };
    let relative = shown(&launch::Inputs::new(&rel, "no-store", support::settings()));
    assert!(
        relative.contains(&format!("{rel}/names/libSceIme.yaml")),
        "{relative}"
    );
    assert!(
        !relative.replace(&rel, "<given>").contains(&absolute),
        "{relative}"
    );
    let named = shown(&launch::Inputs::new(
        &absolute,
        "no-store",
        support::settings(),
    ));
    assert!(named.contains(&absolute), "{named}");
    assert!(launch::open_library(
        "libSceNothing",
        &launch::Inputs::new(&rel, "no-store", support::settings())
    )
    .is_err());
    assert_eq!(
        Path::new("names/x.yaml"),
        launch::under(Path::new("."), "names/x.yaml")
    );
    assert_eq!(
        Path::new("../names/x.yaml"),
        launch::under(Path::new(".."), "names/x.yaml")
    );
}
