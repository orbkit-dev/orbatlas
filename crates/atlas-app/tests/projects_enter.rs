// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-64: the desktop's projects enter the project they open (ps4-abi ABI-136.4), and one that
//! does not open leaves the working directory as it was. A binary of its own: it changes the
//! process's working directory, which no other test may see.

mod support;

use atlas_api::{NewProject, Projects};
use atlas_app::commands::in_project::SYSTEM_LIB;
use atlas_app::commands::Locator;
use atlas_app::projects::AppProjects;
use atlas_project::Store;

#[test]
fn a_project_opened_is_entered_and_one_refused_leaves_the_directory() {
    let dir = std::env::temp_dir().join(format!("atlas-app-enter-{}", std::process::id()));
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
        store_var: Some(store.clone().into_os_string()),
    };
    let start = std::env::current_dir().expect("cwd");
    let mut projects = AppProjects::new(locator, Ok(support::settings()), &dir).entering();
    // Control first: one refused leaves the directory as it was.
    std::fs::create_dir_all(dir.join("plain")).expect("mkdir");
    assert!(projects.open("plain").is_err());
    assert_eq!(std::env::current_dir().expect("cwd"), start);
    let a = projects
        .create(&NewProject {
            root: "fresh".into(),
            store: None,
            platform: "ps4".into(),
            firmware: None,
        })
        .unwrap_or_else(|r| panic!("{r}"));
    let here = std::env::current_dir().expect("cwd");
    assert_eq!(here, dir.join("fresh"));
    let p = a.project(a.revision()).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(p.root, dir.join("fresh").display().to_string());
    assert_eq!(p.firmware.as_deref(), Some("11.00"));
    std::env::set_current_dir(&start).expect("back");
    std::fs::remove_dir_all(&dir).ok();
}
