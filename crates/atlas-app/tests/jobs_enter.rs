// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-66.5: a job keeps the paths of its own project. The desktop enters each project it opens,
//! so the working directory may be another project's while a job of the first still runs or is
//! finished; the job writes into the project it was started in, whose place it took when that
//! project opened. A binary of its own: it changes the process's working directory.

mod support;

use atlas_api::{Job, NewProject, Projects, StartJob};
use atlas_app::commands::in_project::SYSTEM_LIB;
use atlas_app::commands::Locator;
use atlas_app::projects::AppProjects;
use atlas_project::Store;

#[test]
fn a_job_writes_into_its_own_project_whatever_the_working_directory_is_by_then() {
    let dir = std::env::temp_dir().join(format!("atlas-app-jobs-enter-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("mkdir");
    let dir = std::fs::canonicalize(&dir).expect("canonical");
    let tiny = atlas_testkit::sce::build(&dir.join("build"), &[]).expect("tiny.c builds");
    let lib = dir.join("dump").join(SYSTEM_LIB);
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::copy(&tiny, lib.join("libSceTiny.sprx")).expect("copy");
    let store = dir.join("store");
    Store::init(&store)
        .and_then(|s| {
            s.add_firmware(
                &dir.join("dump"),
                "ps4",
                "11.00",
                &atlas_app::commands::store::read_dump,
            )
        })
        .expect("a store");
    let locator = Locator {
        home: Some(dir.join("home")),
        store_var: Some(store.into_os_string()),
    };
    let start = std::env::current_dir().expect("cwd");
    let mut projects = AppProjects::new(locator, Ok(support::settings()), &dir).entering();
    let new = |root: &str| NewProject {
        root: root.into(),
        store: None,
        platform: "ps4".into(),
        firmware: None,
    };
    let mut first = projects
        .create(&new("first"))
        .unwrap_or_else(|r| panic!("{r}"));
    // Another project opened meanwhile: the window is in it now.
    let _second = projects
        .create(&new("second"))
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(std::env::current_dir().expect("cwd"), dir.join("second"));
    // The first's job started after: it still measures the first.
    let against = first.revision();
    let started = first
        .start_job(StartJob {
            against,
            job: Job::Measure {
                library: "libSceTiny".into(),
                firmware: None,
                platform: None,
            },
        })
        .unwrap_or_else(|r| panic!("{r}"));
    let since = std::time::Instant::now();
    while !started.watch.progress().state.ended() {
        assert!(since.elapsed().as_secs() < 600, "the job ran on");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    first
        .finish_job(started.id)
        .unwrap_or_else(|r| panic!("{r}"));
    let written = |root: &str| {
        dir.join(root)
            .join("measured/ps4/libSceTiny/core.json")
            .is_file()
    };
    assert!(
        written("first"),
        "the job did not write into its own project"
    );
    // Control: resolved against the working directory, it would have written into the second.
    assert!(
        !written("second"),
        "the job wrote into the project entered after it"
    );
    assert!(!std::path::Path::new("measured/ps4/libSceTiny").exists());
    std::env::set_current_dir(&start).expect("back");
    std::fs::remove_dir_all(&dir).ok();
}
