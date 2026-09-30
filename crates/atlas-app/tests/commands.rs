// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.11: a project made from ps4-abi's committed data (`commands::project::import_ps4_abi`) holds
//! that commit's data byte for byte and an orbatlas.toml recording the commit and the measuring
//! digest its measured/ names; what the import and the desktop's open refuse, each with its
//! control. No store is read.

mod support;

use std::path::PathBuf;

use atlas_app::commands::project::{import_ps4_abi, open, PROJECT_FILE};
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
fn an_imported_project_holds_the_commits_data_and_records_where_it_came_from() {
    let s = Scratch::new("import");
    let project = import_ps4_abi(
        atlas_testkit::reference::dir(),
        atlas_testkit::reference::commit(),
        &s.0,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(project
        .file
        .orbatlas
        .commit
        .starts_with(atlas_testkit::reference::commit()));
    assert_eq!(project.file.orbatlas.commit.len(), 40);
    assert_eq!(
        project.file.orbatlas.measuring_digest,
        "559afa7d3f0883c9d8c701d68ab98fb873e3a3332aacc5b243cfc9f7fc0a9159"
    );
    // The data is the commit's, as the tests' own extraction reads it.
    for rel in [
        "measured/libSceRandom.json",
        "names/libkernel.yaml",
        "external/ps4libdoc/source.json",
        "include/orbis/libSceRandom.h",
        "man/man3/sceRandomGetRandomNumber.3",
    ] {
        assert_eq!(
            std::fs::read(s.0.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}")),
            std::fs::read(support::root().join(rel)).expect("extracted"),
            "{rel}"
        );
    }
    assert!(!s.0.join(".ps4-abi.tar").exists(), "the archive is removed");
    // The controls: a directory that holds something, and a commit the checkout lacks.
    let Err(again) = import_ps4_abi(
        atlas_testkit::reference::dir(),
        atlas_testkit::reference::commit(),
        &s.0,
    ) else {
        panic!("a non-empty directory is refused");
    };
    assert!(again.contains("not empty"), "{again}");
    let t = Scratch::new("nocommit");
    let Err(why) = import_ps4_abi(atlas_testkit::reference::dir(), "0000000000000000", &t.0) else {
        panic!("no such commit is refused");
    };
    assert!(why.contains("git rev-parse"), "{why}");
}

#[test]
fn open_refuses_what_is_not_a_project_and_a_layout_it_does_not_read() {
    let s = Scratch::new("open");
    std::fs::create_dir_all(&s.0).expect("mkdir");
    let locator = Locator {
        home: Some(s.0.clone()),
        store_var: None,
    };
    let why = open(&s.0, None, &locator, Some(support::settings()))
        .err()
        .expect("no orbatlas.toml");
    assert!(why.contains("is not a project"), "{why}");
    let p = Scratch::new("open-project");
    import_ps4_abi(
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
    let why = open(&p.0, None, &locator, Some(support::settings()))
        .err()
        .expect("another layout");
    assert!(why.contains("measured is data/measured"), "{why}");
    // The control: the conventional layout passes, and is refused only for the store, which this
    // home does not name.
    std::fs::write(&file, text).expect("restored");
    let why = open(&p.0, None, &locator, Some(support::settings()))
        .err()
        .expect("no store");
    assert!(why.contains("no store configured"), "{why}");
}
