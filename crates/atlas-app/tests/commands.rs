// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.11, ATL-9.6: a project checked out from the reference data (`commands::project::checkout`,
//! at its clone's HEAD, decision-22) holds that commit's files byte for byte, its orbatlas.toml
//! among them;
//! what the checkout and the desktop's open refuse, each with its control. No store is read.

mod support;

use atlas_app::commands::project::{checkout, open, PROJECT_FILE};
use atlas_app::commands::Locator;

fn is_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

struct Scratch {
    root: std::path::PathBuf,
    _temp: atlas_testkit::temp::TempDir,
}

impl Scratch {
    fn new(_name: &str) -> Scratch {
        let temp = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        Scratch {
            root: temp.join("project"),
            _temp: temp,
        }
    }
}

#[test]
fn a_checked_out_project_holds_the_commits_files_and_its_project_file() {
    let s = Scratch::new("checkout");
    let project = checkout(
        atlas_testkit::reference::dir(),
        atlas_testkit::reference::commit(),
        &s.root,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    // The project file is the commit's. (That it names this orbatlas's measuring digest is a rule
    // of the data that goes red after a change of the measuring code until orbdata is regenerated:
    // atlas-cli's store test, decision-22.)
    assert_eq!(
        std::fs::read(s.root.join(PROJECT_FILE)).expect("orbatlas.toml"),
        atlas_testkit::reference::file(PROJECT_FILE).expect("the commit's orbatlas.toml")
    );
    assert!(is_hex(&project.file.orbatlas.measuring_digest));
    // The data is the commit's, every file, as the tests' own extraction reads it.
    let every: Vec<String> = atlas_testkit::reference::DATA
        .iter()
        .flat_map(|d| atlas_testkit::reference::listed(d))
        .collect();
    assert!(every.len() > 20, "{every:?}");
    for rel in &every {
        assert_eq!(
            std::fs::read(s.root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}")),
            std::fs::read(support::root().join(rel)).expect("extracted"),
            "{rel}"
        );
    }
    assert!(
        !s.root.join(".checkout.tar").exists(),
        "the archive is removed"
    );
    // The controls: a directory that holds something, a commit the clone lacks, and a commit that
    // is no project (of a repository of the test's own, with no orbatlas.toml).
    let Err(again) = checkout(
        atlas_testkit::reference::dir(),
        atlas_testkit::reference::commit(),
        &s.root,
    ) else {
        panic!("a non-empty directory is refused");
    };
    assert!(again.contains("not empty"), "{again}");
    let t = Scratch::new("nocommit");
    let Err(why) = checkout(atlas_testkit::reference::dir(), "0000000000000000", &t.root) else {
        panic!("no such commit is refused");
    };
    assert!(why.contains("git rev-parse"), "{why}");
    let bare = Scratch::new("no-project");
    std::fs::create_dir_all(bare.root.join("names")).expect("mkdir");
    std::fs::write(bare.root.join("names/libX.yaml"), "library: \"libX\"\n").expect("written");
    let git = |args: &[&str]| {
        let o = atlas_testkit::git::git()
            .arg("-C")
            .arg(&bare.root)
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
            ])
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(args)
            .output()
            .expect("git runs");
        assert!(
            o.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["add", "names"]);
    git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.invalid",
        "commit",
        "-q",
        "-m",
        "no project",
    ]);
    let first = atlas_testkit::reference::head_of(&bare.root).expect("a commit");
    let Err(why) = checkout(&bare.root, &first, &t.root) else {
        panic!("a commit without orbatlas.toml is refused");
    };
    assert!(why.contains("not a project"), "{why}");
    assert!(!t.root.exists(), "nothing is written for a refusal");
}

#[test]
fn open_refuses_what_is_not_a_project_and_a_layout_it_does_not_read() {
    let s = Scratch::new("open");
    std::fs::create_dir_all(&s.root).expect("mkdir");
    let locator = Locator {
        home: Some(s.root.clone()),
        store_var: None,
    };
    let why = open(&s.root, None, &locator, Ok(support::settings()))
        .err()
        .expect("no orbatlas.toml");
    assert!(why.contains("is not a project"), "{why}");
    let p = Scratch::new("open-project");
    checkout(
        atlas_testkit::reference::dir(),
        atlas_testkit::reference::commit(),
        &p.root,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    // A project whose file puts measured/ elsewhere.
    let file = p.root.join(PROJECT_FILE);
    let text = std::fs::read_to_string(&file).expect("the file");
    std::fs::write(
        &file,
        text.replace("measured = \"measured\"", "measured = \"data/measured\""),
    )
    .expect("written");
    let why = open(&p.root, None, &locator, Ok(support::settings()))
        .err()
        .expect("another layout");
    assert!(why.contains("measured is data/measured"), "{why}");
    // The control: the conventional layout passes, and is refused only for the store, which this
    // home does not name.
    std::fs::write(&file, text).expect("restored");
    let why = open(&p.root, None, &locator, Ok(support::settings()))
        .err()
        .expect("no store");
    assert!(why.contains("no store configured"), "{why}");
}
