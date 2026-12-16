// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-64, ATL-66.5 over a store and projects of the test's own: atlas-app's projects open a
//! project by its directory and make one with its store, its platform and its firmware, each
//! refusal at its field as atlas-fake's are; a project made for PS5 lists its store's PS5
//! libraries as not measured yet, opens measured/ps5/ where it has it, and refuses to measure as
//! PS4; the window's atlas with no project says so and still reads a store. The home is the
//! test's own, so no configuration of the person's is read or written. Every check with its
//! control.

mod support;

use std::path::{Path, PathBuf};

use atlas_api::{Atlas, Configure, Job, NewProject, ProjectChange, Projects, Refusal, StartJob};
use atlas_app::commands::in_project::{in_project, InProject, SYSTEM_LIB};
use atlas_app::commands::{Cache, Io, Locator};
use atlas_app::projects::{AppProjects, Closed, NO_PROJECT};
use atlas_project::{Project, Store, Tool};

struct Scratch(atlas_testkit::temp::TempDir);

/// A store holding PS4 11.00 (tiny's module and its caller) and PS5 7.00 (the caller alone, built
/// as a PS5 module), and a PS4 project that measured libSceTiny from it.
struct World {
    s: Scratch,
    store: PathBuf,
}

impl World {
    fn new(_name: &str) -> World {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("mkdir");
        let s = Scratch(dir);
        let build = s.0.join("build");
        let tiny = atlas_testkit::sce::build(&build.join("tiny"), &[]).expect("tiny.c builds");
        let caller = atlas_testkit::sce::build_caller(&build.join("caller")).expect("caller");
        let caller5 =
            atlas_testkit::sce::build_caller_ps5(&build.join("caller5")).expect("PS5 caller");
        let ps4 = s.0.join("dump4").join(SYSTEM_LIB);
        std::fs::create_dir_all(&ps4).expect("mkdir");
        std::fs::copy(&tiny, ps4.join("libSceTiny.sprx")).expect("copy");
        std::fs::copy(&caller, ps4.join("libSceTinyCaller.sprx")).expect("copy");
        let ps5 = s.0.join("dump5").join(SYSTEM_LIB);
        std::fs::create_dir_all(&ps5).expect("mkdir");
        std::fs::copy(&caller5, ps5.join("libSceTinyCaller.sprx")).expect("copy");
        let store = s.0.join("store");
        Store::init(&store)
            .and_then(|st| {
                st.add_firmware(
                    &s.0.join("dump4"),
                    "ps4",
                    "11.00",
                    &atlas_app::commands::store::read_dump,
                )?;
                st.add_firmware(
                    &s.0.join("dump5"),
                    "ps5",
                    "7.00",
                    &atlas_app::commands::store::read_dump,
                )
            })
            .expect("a store");
        let w = World { s, store };
        let project = w.s.0.join("project");
        std::fs::create_dir_all(&project).expect("mkdir");
        let mut p = Project::create(
            &project,
            Tool {
                commit: "0".repeat(40),
                measuring_digest: atlas_app::commands::project::running().measuring_digest,
            },
        )
        .expect("a project");
        p.file.store.needs = vec!["ps4/firmware/11.00".into()];
        p.save().expect("saved");
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = in_project(
            &InProject {
                root: project,
                library: Some("libSceTiny".into()),
                ..InProject::default()
            },
            &w.locator(),
            Cache::at(&w.s.0.join("home")),
            &mut Io {
                out: &mut out,
                err: &mut err,
            },
        );
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
        w
    }

    /// A home of the test's own, the store named by the variable.
    fn locator(&self) -> Locator {
        Locator {
            home: Some(self.s.0.join("home")),
            store_var: Some(self.store.clone().into_os_string()),
        }
    }

    /// atlas-app's projects under the scratch directory, with no store located: one is given.
    fn projects(&self) -> AppProjects {
        let locator = Locator {
            home: Some(self.s.0.join("home")),
            store_var: None,
        };
        AppProjects::new(locator, Ok(support::settings()), &self.s.0)
    }

    fn new_project(&self, root: &str, platform: &str, firmware: Option<&str>) -> NewProject {
        NewProject {
            root: root.into(),
            store: Some(self.store.display().to_string()),
            platform: platform.into(),
            firmware: firmware.map(str::to_string),
        }
    }
}

fn field(r: Refusal) -> (Option<String>, String) {
    match r {
        Refusal::Refused { field, why } => (field, why),
        other => panic!("not refused at a field: {other:?}"),
    }
}

fn project_of(a: &dyn Atlas) -> atlas_api::Project {
    a.project(a.revision()).unwrap_or_else(|r| panic!("{r}"))
}

fn needs(dir: &Path) -> Vec<String> {
    Project::open(dir).expect("a project").file.store.needs
}

#[test]
fn a_project_opens_by_its_directory_and_what_is_none_is_refused_at_the_directory() {
    let w = World::new("open");
    let mut projects = AppProjects::new(w.locator(), Ok(support::settings()), &w.s.0);
    let a = projects.open("project").unwrap_or_else(|r| panic!("{r}"));
    let p = project_of(a.as_ref());
    assert!(p.root.ends_with("project"), "{}", p.root);
    assert_eq!(
        (p.platform.as_str(), p.firmware.as_deref()),
        ("ps4", Some("11.00"))
    );
    assert_eq!(p.libraries.len(), 1, "{:?}", p.libraries);
    assert!(!a.functions().is_empty(), "libSceTiny lists no function");
    // Control: a directory with no project file, and none typed, are refused at the directory.
    std::fs::create_dir_all(w.s.0.join("plain")).expect("mkdir");
    let (f, why) = field(projects.open("plain").err().expect("refused"));
    assert_eq!(f.as_deref(), Some("directory"));
    assert!(why.contains("is not a project"), "{why}");
    let (f, _) = field(projects.open("  ").err().expect("refused"));
    assert_eq!(f.as_deref(), Some("directory"));
}

#[test]
fn description_open_refuses_an_alternate_image_with_base_control() {
    let w = World::new("description-image");
    let root = w.s.0.join("project");
    let mut id = atlas_api::ReviewFunctionId {
        platform: "ps4".into(),
        firmware: "11.00".into(),
        function: atlas_api::FunctionId::in_image("libSceTiny", "inventedNid", "alternate.sprx"),
    };
    let open = |id: &atlas_api::ReviewFunctionId| {
        atlas_app::commands::project::open_description(
            &root,
            id,
            &w.locator(),
            Ok(support::settings()),
        )
    };
    assert_eq!(
        open(&id).err().unwrap(),
        id.function.require_base_image().unwrap_err().to_string()
    );
    id.function = atlas_api::FunctionId::base("libSceTiny", "inventedNid");
    let opened = open(&id).unwrap();
    assert_eq!(
        opened.app.project(opened.app.revision()).unwrap().platform,
        "ps4"
    );
}

#[test]
fn session_selectors_validate_platform_and_project_firmware_with_removed_need_control() {
    let w = World::new("session-selectors");
    let root = w.s.0.join("project");
    let open = |platform, firmware| {
        atlas_app::commands::project::open_read_only_on(
            &root,
            platform,
            firmware,
            &w.locator(),
            Ok(support::settings()),
        )
    };
    atlas_app::commands::project::join(&root, "ps5", "7.00").unwrap();
    let selected = open(Some("ps5"), Some("7.00")).unwrap();
    let selected = project_of(&selected.app);
    assert_eq!(
        (selected.platform.as_str(), selected.firmware.as_deref()),
        ("ps5", Some("7.00"))
    );
    let default = open(None, None).unwrap();
    let default = project_of(&default.app);
    assert_eq!(
        (default.platform.as_str(), default.firmware.as_deref()),
        ("ps4", Some("11.00"))
    );
    assert_eq!(
        open(Some("unknown"), None).err().unwrap(),
        "unknown is no platform: one of ps4, ps5"
    );
    for (platform, firmware) in [("ps5", "99.99"), ("ps5", "11.00"), ("ps4", "7.00")] {
        assert_eq!(
            open(Some(platform), Some(firmware)).err().unwrap(),
            format!("{platform} firmware {firmware} is not needed by this project")
        );
    }
    // Control: the store still has PS5 7.00, but removing its need refuses that same selection.
    let mut project = Project::open(&root).unwrap();
    project
        .file
        .store
        .needs
        .retain(|need| !need.starts_with("ps5/"));
    project.save().unwrap();
    assert_eq!(
        open(Some("ps5"), Some("7.00")).err().unwrap(),
        "ps5 firmware 7.00 is not needed by this project"
    );
}

#[test]
fn a_new_project_is_made_with_its_store_and_firmware_and_opens_again_as_made() {
    let w = World::new("create");
    let mut projects = w.projects();
    let a = projects
        .create(&w.new_project("fresh", "ps4", Some("11.00")))
        .unwrap_or_else(|r| panic!("{r}"));
    let p = project_of(a.as_ref());
    assert_eq!(
        (p.platform.as_str(), p.firmware.as_deref()),
        ("ps4", Some("11.00"))
    );
    assert!(p.libraries.is_empty(), "{:?}", p.libraries);
    assert!(
        p.unmeasured.contains(&"libSceTiny".to_string()),
        "{:?}",
        p.unmeasured
    );
    assert!(a.functions().is_empty());
    let progress = a
        .progress(a.revision())
        .expect("nothing to count is no refusal");
    assert!(progress.libraries.is_empty());
    let fresh = w.s.0.join("fresh");
    assert_eq!(needs(&fresh), vec!["ps4/firmware/11.00".to_string()]);
    // The firmware the names are for, fixed (docs/ui/redesign.md 11.7).
    let mut a = a;
    let (f, why) = field(
        a.configure(Configure {
            against: a.revision(),
            change: ProjectChange::Firmware {
                platform: "ps4".into(),
                firmware: "9.00".into(),
            },
        })
        .expect_err("refused"),
    );
    assert_eq!(f.as_deref(), Some("firmware"));
    assert_eq!(why, atlas_api::firmware_fixed("ps4", "11.00"));
    // A PS4 project measures: the job starts.
    a.start_job(StartJob {
        against: a.revision(),
        job: Job::Measure {
            library: "libSceTinyCaller".into(),
            firmware: None,
            platform: None,
        },
    })
    .unwrap_or_else(|r| panic!("{r}"));
    // Opened again, as it was made, over the store the person's configuration names.
    let mut again = AppProjects::new(w.locator(), Ok(support::settings()), &w.s.0);
    let b = again.open("fresh").unwrap_or_else(|r| panic!("{r}"));
    let q = project_of(b.as_ref());
    assert_eq!(
        (q.platform.as_str(), q.firmware.as_deref()),
        ("ps4", Some("11.00"))
    );
    // Controls: made again, refused; a store not there, at the store; a firmware the store does
    // not hold, at the firmware; and nothing of either written.
    let (f, why) = field(
        projects
            .create(&w.new_project("fresh", "ps4", Some("11.00")))
            .err()
            .expect("refused"),
    );
    assert_eq!(
        (f.as_deref(), why.as_str()),
        (Some("directory"), "fresh is a project already: open it")
    );
    let mut nowhere = w.new_project("elsewhere", "ps4", None);
    nowhere.store = Some(w.s.0.join("nowhere").display().to_string());
    let (f, _) = field(projects.create(&nowhere).err().expect("refused"));
    assert_eq!(f.as_deref(), Some("store"));
    let (f, why) = field(
        projects
            .create(&w.new_project("elsewhere", "ps4", Some("9.00")))
            .err()
            .expect("refused"),
    );
    assert_eq!(
        (f.as_deref(), why.as_str()),
        (Some("firmware"), "the store holds no ps4 9.00")
    );
    assert!(
        !w.s.0.join("elsewhere").exists(),
        "a refused project was written"
    );
}

#[test]
fn a_ps5_project_lists_its_store_s_ps5_libraries_as_not_measured_yet_and_measures_them() {
    let w = World::new("ps5");
    let mut projects = w.projects();
    let mut a = projects
        .create(&w.new_project("five", "ps5", Some("7.00")))
        .unwrap_or_else(|r| panic!("{r}"));
    let p = project_of(a.as_ref());
    assert_eq!(
        (p.platform.as_str(), p.firmware.as_deref()),
        ("ps5", Some("7.00"))
    );
    assert!(p.libraries.is_empty());
    // Read by the PS5 reader from ps5/firmware/7.00, which holds the caller alone.
    assert_eq!(p.unmeasured, vec!["libSceTinyCaller".to_string()]);
    assert_eq!(
        needs(&w.s.0.join("five")),
        vec!["ps5/firmware/7.00".to_string()]
    );
    assert!(a.progress(a.revision()).is_ok());
    // ATL-66.3: Measure on the PS5 session measures PS5's library into measured/ps5/, its image
    // read by the PS5 reader and mapped with PS5's loader.
    let started = a
        .start_job(StartJob {
            against: a.revision(),
            job: Job::Measure {
                library: "libSceTinyCaller".into(),
                firmware: None,
                platform: None,
            },
        })
        .unwrap_or_else(|r| panic!("{r}"));
    let since = std::time::Instant::now();
    while !started.watch.progress().state.ended() && since.elapsed().as_secs() < 120 {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let lines = started.watch.progress().lines.join("\n");
    a.finish_job(started.id)
        .unwrap_or_else(|r| panic!("{r}: {lines}"));
    let five = w.s.0.join("five/measured");
    let doc = support::ime::read_doc(&five.join("ps5/libSceTinyCaller"));
    assert_eq!(
        (&doc["image"]["platform"], &doc["image"]["firmware"]),
        (&"ps5".into(), &"7.00".into())
    );
    // Control: nothing of PS4's root is written.
    assert!(!five.join("ps4/libSceTinyCaller").exists());
    // Control: a PS4 project over the same store lists PS4's, libSceTiny among them.
    let b = projects
        .create(&w.new_project("four", "ps4", Some("11.00")))
        .unwrap_or_else(|r| panic!("{r}"));
    let q = project_of(b.as_ref());
    assert!(
        q.unmeasured.contains(&"libSceTiny".to_string()),
        "{:?}",
        q.unmeasured
    );
}

#[test]
fn a_ps5_project_opens_its_measured_ps5_directory_and_not_ps4_s() {
    let w = World::new("ps5-measured");
    let mut projects = w.projects();
    projects
        .create(&w.new_project("five", "ps5", Some("7.00")))
        .unwrap_or_else(|r| panic!("{r}"));
    // PS4's measurement of libSceTiny, laid in as PS5 7.00's: the test's own input.
    let mut doc = support::ime::read_doc(&w.s.0.join("project/measured/ps4/libSceTiny"));
    doc["image"]["firmware"] = "7.00".into();
    doc["image"]["platform"] = "ps5".into();
    let five = w.s.0.join("five");
    // Control first: in PS4's measured/ it is not the PS5 project's; it is refused there, a PS5
    // image in PS4's root (decision-20, ATL-66.6).
    crate::support::ime::write_doc(&five.join("measured/ps4/libSceTiny"), &doc);
    let mut locate = AppProjects::new(w.locator(), Ok(support::settings()), &w.s.0);
    match locate.open("five") {
        Ok(a) => panic!("opened on {}", project_of(a.as_ref()).platform),
        Err(r) => assert!(
            r.to_string()
                .contains("the image is PS5's, and this root holds PS4's"),
            "{r}"
        ),
    }
    std::fs::remove_dir_all(five.join("measured/ps4/libSceTiny")).expect("removed");
    std::fs::create_dir_all(five.join("measured/ps5")).expect("mkdir");
    crate::support::ime::write_doc(&five.join("measured/ps5/libSceTiny"), &doc);
    let a = locate.open("five").unwrap_or_else(|r| panic!("{r}"));
    let p = project_of(a.as_ref());
    assert_eq!(
        (p.platform.as_str(), p.firmware.as_deref()),
        ("ps5", Some("7.00"))
    );
    assert_eq!(p.libraries.len(), 1, "{:?}", p.libraries);
    assert!(!a.functions().is_empty(), "measured/ps5/ was not opened");
}

#[test]
fn with_no_project_every_question_says_so_and_a_store_is_still_read() {
    let w = World::new("closed");
    let c = Closed;
    match c.project(c.revision()) {
        Err(Refusal::NotFound { why }) => assert_eq!(why, NO_PROJECT),
        other => panic!("{other:?}"),
    }
    assert!(c.functions().is_empty());
    let store = c
        .store_at(c.revision(), &w.store.display().to_string())
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(store.groups.iter().any(|g| g.group == "ps5/firmware/7.00"));
    // Control: a directory that is no store is refused at the store.
    let (f, _) = field(
        c.store_at(c.revision(), &w.s.0.join("nowhere").display().to_string())
            .expect_err("refused"),
    );
    assert_eq!(f.as_deref(), Some("store"));
}

#[test]
fn a_project_typed_below_the_home_with_a_tilde_opens() {
    let w = World::new("tilde");
    // The home is the scratch directory and the window started elsewhere, so only the tilde finds
    // the project.
    let elsewhere = w.s.0.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("mkdir");
    let locator = Locator {
        home: Some(w.s.0.clone()),
        store_var: Some(w.store.clone().into_os_string()),
    };
    let mut projects = AppProjects::new(locator, Ok(support::settings()), &elsewhere);
    let a = projects.open("~/project").unwrap_or_else(|r| panic!("{r}"));
    assert!(project_of(a.as_ref()).root.ends_with("project"));
    // Control: typed with no tilde it is looked for where the window started, and is not there.
    let (f, why) = field(projects.open("project").err().expect("refused"));
    assert_eq!(f.as_deref(), Some("directory"));
    assert!(why.contains("elsewhere/project is not a project"), "{why}");
}

/// ATL-79: reads through the MCP project's opening path keep no disk cache and change no input.
/// The desktop's normal opening is the control: the same xref query does persist its index.
#[test]
fn read_only_project_queries_leave_the_project_store_and_home_unchanged() {
    use std::collections::BTreeMap;
    fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    files.insert(
                        path.strip_prefix(root).unwrap().to_path_buf(),
                        std::fs::read(path).unwrap(),
                    );
                }
            }
        }
        files
    }
    let w = World::new("read-only");
    let root = w.s.0.join("project");
    let before = snapshot(&w.s.0);
    let opened =
        atlas_app::commands::project::open_read_only(&root, &w.locator(), Ok(support::settings()))
            .unwrap();
    let app = &opened.app;
    let at = app.revision();
    let f = app
        .functions()
        .into_iter()
        .find(|(f, _)| {
            f.library == "libSceTiny" && f.function == atlas_shared::nid(atlas_app::tiny::TINY_PAGE)
        })
        .unwrap()
        .0;
    let c = app.function_c(at, &f).unwrap();
    app.listing(at, &f).unwrap();
    app.function_list(at, &atlas_api::ListQuery::of(&f.library))
        .unwrap();
    app.layouts(at, &f.library).unwrap();
    app.module_state(at, &f.library).unwrap();
    // This small image has no .eh_frame bounds: the address lookup is a read-only refusal.
    assert!(app.function_at(at, &f.library, c.address).is_err());
    app.call_sites(at, &f).unwrap();
    assert_eq!(app.revision(), at);
    assert!(app.unsaved(at).unwrap().files.is_empty());
    drop(opened);
    assert!(
        snapshot(&w.s.0) == before,
        "read-only queries changed files"
    );
    let desktop =
        atlas_app::commands::project::open(&root, None, &w.locator(), Ok(support::settings()))
            .unwrap();
    desktop.app.call_sites(desktop.app.revision(), &f).unwrap();
    drop(desktop);
    assert!(
        snapshot(&w.s.0) != before,
        "control: a desktop query writes its persistent xref cache"
    );
}
