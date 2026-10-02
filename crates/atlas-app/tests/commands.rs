// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.11, ATL-9.6: a project checked out from the reference data (`commands::project::checkout`)
//! holds that commit's files byte for byte, its orbatlas.toml among them;
//! what the checkout and the desktop's open refuse, each with its control. No store is read.

mod support;

use std::path::PathBuf;

use atlas_app::commands::project::{checkout, open, PROJECT_FILE};
use atlas_app::commands::Locator;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir =
            std::env::temp_dir().join(format!("atlas-app-commands-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

#[test]
fn a_checked_out_project_holds_the_commits_files_and_its_project_file() {
    let s = Scratch::new("checkout");
    let project = checkout(
        atlas_testkit::reference::dir(),
        atlas_testkit::reference::commit(),
        &s.0,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    // The project file is the commit's, and names this orbatlas's measuring digest.
    assert_eq!(
        std::fs::read(s.0.join(PROJECT_FILE)).expect("orbatlas.toml"),
        atlas_testkit::reference::file(PROJECT_FILE).expect("the commit's orbatlas.toml")
    );
    assert_eq!(
        project.file.orbatlas.measuring_digest,
        atlas_app::commands::project::running().measuring_digest
    );
    // The data is the commit's, as the tests' own extraction reads it.
    for rel in [
        "measured/libSceRandom.json",
        "names/libkernel.yaml",
        "external/ps4libdoc/source.json",
    ] {
        assert_eq!(
            std::fs::read(s.0.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}")),
            std::fs::read(support::root().join(rel)).expect("extracted"),
            "{rel}"
        );
    }
    assert!(
        !s.0.join(".checkout.tar").exists(),
        "the archive is removed"
    );
    // The controls: a directory that holds something, a commit the clone lacks, and a commit of
    // the clone that is no project (its first, from before orbatlas.toml).
    let Err(again) = checkout(
        atlas_testkit::reference::dir(),
        atlas_testkit::reference::commit(),
        &s.0,
    ) else {
        panic!("a non-empty directory is refused");
    };
    assert!(again.contains("not empty"), "{again}");
    let t = Scratch::new("nocommit");
    let Err(why) = checkout(atlas_testkit::reference::dir(), "0000000000000000", &t.0) else {
        panic!("no such commit is refused");
    };
    assert!(why.contains("git rev-parse"), "{why}");
    let first = String::from_utf8(atlas_testkit::reference::git(&[
        "rev-list",
        "--max-parents=0",
        atlas_testkit::reference::commit(),
    ]))
    .expect("UTF-8");
    let first = first.lines().next().expect("a first commit");
    let Err(why) = checkout(atlas_testkit::reference::dir(), first, &t.0) else {
        panic!("a commit without orbatlas.toml is refused");
    };
    assert!(why.contains("not a project"), "{why}");
    assert!(!t.0.exists(), "nothing is written for a refusal");
}

#[test]
fn open_refuses_what_is_not_a_project_and_a_layout_it_does_not_read() {
    let s = Scratch::new("open");
    std::fs::create_dir_all(&s.0).expect("mkdir");
    let locator = Locator {
        home: Some(s.0.clone()),
        store_var: None,
    };
    let why = open(&s.0, None, &locator, Ok(support::settings()))
        .err()
        .expect("no orbatlas.toml");
    assert!(why.contains("is not a project"), "{why}");
    let p = Scratch::new("open-project");
    checkout(
        atlas_testkit::reference::dir(),
        atlas_testkit::reference::commit(),
        &p.0,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    // A project whose file puts measured/ elsewhere.
    let file = p.0.join(PROJECT_FILE);
    let text = std::fs::read_to_string(&file).expect("the file");
    std::fs::write(
        &file,
        text.replace("measured = \"measured\"", "measured = \"data/measured\""),
    )
    .expect("written");
    let why = open(&p.0, None, &locator, Ok(support::settings()))
        .err()
        .expect("another layout");
    assert!(why.contains("measured is data/measured"), "{why}");
    // The control: the conventional layout passes, and is refused only for the store, which this
    // home does not name.
    std::fs::write(&file, text).expect("restored");
    let why = open(&p.0, None, &locator, Ok(support::settings()))
        .err()
        .expect("no store");
    assert!(why.contains("no store configured"), "{why}");
}
