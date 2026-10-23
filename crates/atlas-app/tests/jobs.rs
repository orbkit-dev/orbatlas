// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-12 over a synthetic project and a store of the test's own: the long jobs of atlas-api,
//! answered by atlas-app over atlas-cli's own paths. Regenerate swaps measured/ in only when the
//! whole run succeeded, records this orbatlas's digest and takes the note away, and a failed run
//! leaves measured/ and orbatlas.toml as they were; Measure writes the file `measure --library`
//! writes; the store's adds add; each refusal names its field. Every check with its control.

mod support;

use std::path::{Path, PathBuf};

use atlas_api::{Atlas, Job, JobProgress, JobState, Refusal, StartJob};
use atlas_app::api::App;
use atlas_app::commands::in_project::{all_into, in_project, Context, InProject, Ran, SYSTEM_LIB};
use atlas_app::commands::{Cache, Io, Locator};
use atlas_project::{Project, Store, Tool};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A project over a store of its own: firmware 11.00's system/common/lib holds tiny's module and
/// its caller; a dump of both and a title (the caller) lie beside it, to be added.
struct World {
    s: Scratch,
    project: PathBuf,
    store: PathBuf,
}

impl World {
    fn new(name: &str) -> World {
        let dir =
            std::env::temp_dir().join(format!("atlas-app-jobs-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("mkdir");
        let s = Scratch(std::fs::canonicalize(&dir).expect("canonical"));
        let build = s.0.join("build");
        let tiny = atlas_testkit::sce::build(&build.join("tiny"), &[]).expect("tiny.c builds");
        let caller = atlas_testkit::sce::build_caller(&build.join("caller")).expect("caller");
        let lib = s.0.join("dump").join(SYSTEM_LIB);
        std::fs::create_dir_all(&lib).expect("mkdir");
        std::fs::copy(&tiny, lib.join("libSceTiny.sprx")).expect("copy");
        std::fs::copy(&caller, lib.join("libSceTinyCaller.sprx")).expect("copy");
        let apps = s.0.join("apps");
        std::fs::create_dir_all(&apps).expect("mkdir");
        std::fs::copy(&caller, apps.join("app.sprx")).expect("copy");
        let store = s.0.join("store");
        Store::init(&store)
            .and_then(|st| {
                st.add_firmware(
                    &s.0.join("dump"),
                    "ps4",
                    "11.00",
                    &atlas_app::commands::store::read_dump,
                )
            })
            .expect("a store");
        let project = s.0.join("project");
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
        let w = World { s, project, store };
        let (code, _, err) = w.cli(InProject {
            library: Some("libSceTiny".into()),
            ..InProject::default()
        });
        assert_eq!(code, 0, "{err}");
        w
    }

    fn locator(&self) -> Locator {
        Locator {
            home: Some(self.s.0.join("home")),
            store_var: Some(self.store.clone().into_os_string()),
        }
    }

    fn measured(&self) -> PathBuf {
        self.project.join("measured")
    }

    /// atlas-cli's `measure` in the project.
    fn cli(&self, m: InProject) -> (i32, String, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = in_project(
            &InProject {
                root: self.project.clone(),
                ..m
            },
            &self.locator(),
            Cache::at(&self.s.0.join("home")),
            &mut Io {
                out: &mut out,
                err: &mut err,
            },
        );
        (
            code,
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        )
    }

    /// The project opened as the desktop opens it.
    fn open(&self) -> App {
        atlas_app::commands::project::open(
            &self.project,
            Some("libSceTiny"),
            &self.locator(),
            Ok(support::settings()),
        )
        .unwrap_or_else(|e| panic!("{e}"))
        .app
    }

    fn digest(&self, digest: &str) {
        let mut p = Project::open(&self.project).expect("open");
        p.file.orbatlas.measuring_digest = digest.into();
        p.save().expect("saved");
    }

    fn project_file(&self) -> String {
        std::fs::read_to_string(self.project.join("orbatlas.toml")).expect("orbatlas.toml")
    }

    /// Whatever a job left beside the data.
    fn leftovers(&self) -> Vec<String> {
        std::fs::read_dir(&self.project)
            .expect("the project")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(".orbatlas-job"))
            .collect()
    }
}

/// Every file below `dir`, relative, with its bytes.
fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn go(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in std::fs::read_dir(dir).expect("read").flatten() {
            let p = e.path();
            if p.is_dir() {
                go(root, &p, out);
            } else {
                let rel = p.strip_prefix(root).expect("below").display().to_string();
                out.push((rel, std::fs::read(&p).expect("read")));
            }
        }
    }
    let mut out = Vec::new();
    go(dir, dir, &mut out);
    out.sort();
    out
}

/// `job` started and run to its end.
fn run(app: &mut App, job: Job) -> Result<(atlas_api::JobId, JobProgress), Refusal> {
    let against = app.revision();
    let started = app.start_job(StartJob { against, job })?;
    let since = std::time::Instant::now();
    loop {
        let p = started.watch.progress();
        if p.state.ended() {
            return Ok((started.id, p));
        }
        assert!(since.elapsed().as_secs() < 600, "the job ran on: {p:?}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn field(r: Refusal) -> Option<String> {
    match r {
        Refusal::Refused { field, .. } => field,
        other => panic!("not a refusal of a field: {other}"),
    }
}

#[test]
fn regenerate_swaps_measured_in_only_when_the_run_succeeds_and_records_the_digest() {
    let w = World::new("regenerate");
    w.digest(&"0".repeat(64));
    let mut app = w.open();
    let p = app.project(app.revision()).expect("the project");
    let action = p
        .actions
        .first()
        .expect("the digest note offers Regenerate");
    assert_eq!(action.job, Job::Regenerate);
    assert!(
        p.notes[action.note].contains("measuring digest"),
        "{:?}",
        p.notes
    );

    // Control first: a file of measured/ that nothing regenerates fails the run, and measured/
    // and orbatlas.toml are left as they were, the note with them.
    std::fs::write(w.measured().join("ps4/libSceStray.json"), "{}").expect("planted");
    let (before, file) = (tree(&w.measured()), w.project_file());
    let (id, p) = run(&mut app, Job::Regenerate).expect("started");
    assert!(matches!(p.state, JobState::Failed { .. }), "{p:?}");
    assert!(
        p.lines
            .iter()
            .any(|l| l.contains("measured/ps4/libSceStray.json")),
        "{:?}",
        p.lines
    );
    let at = app.revision();
    assert!(app.finish_job(id).is_err());
    assert_eq!(app.revision(), at, "a failed run bumped the revision");
    assert_eq!(
        tree(&w.measured()),
        before,
        "a failed run changed measured/"
    );
    assert_eq!(w.project_file(), file, "a failed run changed orbatlas.toml");
    assert_eq!(w.leftovers(), Vec::<String>::new());
    let p = app.project(app.revision()).expect("the project");
    assert_eq!(p.actions.len(), 1, "the note went with a failed run");

    // The run that succeeds: measured/ and orbatlas.toml are the old ones until it is finished.
    std::fs::remove_file(w.measured().join("ps4/libSceStray.json")).expect("removed");
    let (before, file) = (tree(&w.measured()), w.project_file());
    let (id, p) = run(&mut app, Job::Regenerate).expect("started");
    assert!(matches!(p.state, JobState::Succeeded { .. }), "{p:?}");
    let n = atlas_format::layout::LIBRARY_KINDS.len() as u32;
    assert_eq!((p.done, p.total), (n, Some(n)));
    assert_eq!(
        tree(&w.measured()),
        before,
        "measured/ changed before the finish"
    );
    assert_eq!(w.project_file(), file);
    let at = app.revision();
    let applied = app.finish_job(id).unwrap_or_else(|r| panic!("{r}"));
    assert!(applied.revision.0 > at.0);
    assert!(
        applied.message.contains("measured/ regenerated"),
        "{}",
        applied.message
    );
    assert_eq!(
        Project::open(&w.project)
            .expect("open")
            .file
            .orbatlas
            .measuring_digest,
        atlas_app::commands::project::running().measuring_digest
    );
    let p = app.project(app.revision()).expect("the project");
    assert!(p.actions.is_empty(), "{:?}", p.actions);
    assert!(
        !p.notes.iter().any(|n| n.contains("measuring digest")),
        "{:?}",
        p.notes
    );
    assert_eq!(w.leftovers(), Vec::<String>::new());
    // What it wrote is what atlas-cli's measure --all writes.
    let (code, _, err) = w.cli(InProject {
        check: true,
        ..InProject::default()
    });
    assert_eq!(code, 0, "{err}");
    // A finished job is finished once.
    assert!(app.finish_job(id).is_err());
}

#[test]
fn measure_writes_what_measure_library_writes_and_each_refusal_names_its_field() {
    let w = World::new("measure");
    let mut app = w.open();
    let p = app.project(app.revision()).expect("the project");
    assert_eq!(p.unmeasured, vec!["libSceTinyCaller".to_string()]);
    let at = app.revision();
    for (job, f) in [
        (
            Job::Measure {
                library: "libSceTinyNothing".into(),
                firmware: None,
                platform: None,
            },
            "library",
        ),
        (
            Job::Measure {
                library: "libSceTinyCaller".into(),
                firmware: Some("9.00".into()),
                platform: None,
            },
            "firmware",
        ),
        (
            Job::Measure {
                library: " ".into(),
                firmware: None,
                platform: None,
            },
            "library",
        ),
    ] {
        let r = run(&mut app, job).expect_err("refused");
        assert_eq!(field(r).as_deref(), Some(f));
    }
    assert_eq!(app.revision(), at, "a refusal bumped the revision");
    let (id, p) = run(
        &mut app,
        Job::Measure {
            library: "libSceTinyCaller".into(),
            firmware: None,
            platform: None,
        },
    )
    .expect("started");
    assert!(matches!(p.state, JobState::Succeeded { .. }), "{p:?}");
    assert!(p
        .lines
        .iter()
        .any(|l| l.starts_with("inputs: measure --image <store>/")));
    let file = w.measured().join("ps4/libSceTinyCaller");
    assert!(!file.exists(), "written before the finish");
    app.finish_job(id).unwrap_or_else(|r| panic!("{r}"));
    let out = w.s.0.join("cli");
    let (code, _, err) = w.cli(InProject {
        library: Some("libSceTinyCaller".into()),
        out: Some(out.clone()),
        ..InProject::default()
    });
    assert_eq!(code, 0, "{err}");
    assert_eq!(tree(&file), tree(&out));
    assert_eq!(tree(&file).len(), atlas_format::layout::LIBRARY_KINDS.len());
    let p = app.project(app.revision()).expect("the project");
    assert!(p.unmeasured.is_empty(), "{:?}", p.unmeasured);
    assert!(p.libraries.iter().any(|l| l.library == "libSceTinyCaller"));
    assert_eq!(w.leftovers(), Vec::<String>::new());
}

#[test]
fn the_store_s_adds_add_and_each_refusal_names_its_field() {
    let w = World::new("store");
    let mut app = w.open();
    let dump = w.s.0.join("dump").display().to_string();
    let apps = w.s.0.join("apps").display().to_string();
    let firmware = |dump: &str, platform: &str, fw: &str| Job::AddFirmware {
        dump: dump.into(),
        platform: platform.into(),
        firmware: fw.into(),
    };
    for (job, f) in [
        (firmware("/nonexistent", "ps4", "9.00"), "dump"),
        (firmware(&dump, "ps3", "9.00"), "platform"),
        (firmware(&dump, "ps4", "9"), "firmware"),
        (firmware(&dump, "ps4", "11.00"), "firmware"),
        (
            Job::AddTitle {
                dir: apps.clone(),
                id: Some("NOT AN ID".into()),
            },
            "id",
        ),
        (
            Job::AddTitle {
                dir: apps.clone(),
                id: None,
            },
            "id",
        ),
        (
            Job::AddTitle {
                dir: "/nonexistent".into(),
                id: Some("tinyapps".into()),
            },
            "dir",
        ),
    ] {
        let r = run(&mut app, job).expect_err("refused");
        assert_eq!(field(r).as_deref(), Some(f));
    }
    let groups = |app: &App| -> Vec<String> {
        let p = app.project(app.revision()).expect("the project");
        p.store
            .expect("a store")
            .groups
            .into_iter()
            .map(|g| g.group)
            .collect()
    };
    assert_eq!(groups(&app), vec!["ps4/firmware/11.00".to_string()]);
    // ATL-66.2: the job reads the dump as `store add-firmware` does, and a platform its images are
    // not laid out for fails it, nothing added; the control is the add below.
    let (id, p) = run(&mut app, firmware(&dump, "ps5", "9.00")).expect("started");
    assert!(
        matches!(&p.state, JobState::Failed { why } if why.contains("its images are laid out for ps4, and the platform given is ps5")),
        "{p:?}"
    );
    assert!(app.finish_job(id).is_err(), "a failed job applies nothing");
    assert_eq!(groups(&app), vec!["ps4/firmware/11.00".to_string()]);
    for job in [
        firmware(&dump, "ps4", "9.00"),
        Job::AddTitle {
            dir: apps.clone(),
            id: Some("tinyapps".into()),
        },
    ] {
        let (id, p) = run(&mut app, job).expect("started");
        assert!(matches!(p.state, JobState::Succeeded { .. }), "{p:?}");
        let at = app.revision();
        app.finish_job(id).unwrap_or_else(|r| panic!("{r}"));
        assert!(app.revision().0 > at.0);
    }
    assert_eq!(
        groups(&app),
        vec![
            "ps4/callers/tinyapps".to_string(),
            "ps4/firmware/11.00".into(),
            "ps4/firmware/9.00".into()
        ]
    );
    assert_eq!(
        Store::open(&w.store).and_then(|s| s.verify()).map(|v| v.1),
        Ok(vec![])
    );
}

#[test]
fn measure_all_asked_to_stop_stops_between_files_and_writes_nothing_more() {
    let w = World::new("cancel");
    let mut ctx = Context::open(
        &w.project,
        &w.locator(),
        Cache::at(&w.s.0.join("home")),
        None,
    )
    .expect("the project");
    let to = w.s.0.join("made");
    std::fs::create_dir_all(&to).expect("mkdir");
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut io = Io {
        out: &mut out,
        err: &mut err,
    };
    let measured = w.measured();
    let ran = all_into(&mut ctx, &to, &measured, false, &|| true, &mut io);
    assert_eq!(ran, Ran::Cancelled);
    assert_eq!(tree(&to), vec![], "a cancelled run wrote a file");
    // Control: not asked to stop, it writes every file.
    let ran = all_into(&mut ctx, &to, &measured, false, &|| false, &mut io);
    assert_eq!(ran, Ran::Done(0));
    // A library's files, and the kernel.json of the caller's image, which no library is measured
    // from (ATL-88 stage 2), and the identity kind's files: the class file, the library's and the
    // caller image's (decision-31).
    assert_eq!(
        atlas_format::image_kernel::every(&to),
        ["ps4/images/libSceTinyCaller.sprx"]
    );
    assert_eq!(
        atlas_format::identity::every(&to.join("ps4")),
        [
            "identity/classes.json",
            "images/libSceTinyCaller.sprx/identity.json",
            "libSceTiny/identity.json"
        ]
    );
    assert_eq!(
        tree(&to).len(),
        atlas_format::layout::LIBRARY_KINDS.len() + 1 + 3
    );
}

#[test]
fn firmware_notes_can_be_saved_by_retrying_finish_after_a_failed_save() {
    let w = World::new("firmware-notes-retry");
    let mut app = w.open();
    let group = "ps4/firmware/9.00";
    let job = Job::AddFirmware {
        dump: w.s.0.join("dump").display().to_string(),
        platform: "ps4".into(),
        firmware: "9.00".into(),
    };
    let (id, progress) = run(&mut app, job.clone()).expect("started");
    assert!(matches!(progress.state, JobState::Succeeded { .. }));
    assert!(
        w.store.join(group).is_dir(),
        "already copied into the store"
    );
    let file = w.project.join("orbatlas.toml");
    let before = std::fs::read(&file).unwrap();
    let permissions = std::fs::metadata(&file).unwrap().permissions();
    let mut readonly = permissions.clone();
    readonly.set_readonly(true);
    std::fs::set_permissions(&file, readonly).unwrap();
    let at = app.revision();
    let first = app.finish_job(id);
    let second = app.finish_job(id);
    std::fs::set_permissions(&file, permissions).unwrap();
    for result in [first, second] {
        let refusal = result.expect_err("the project file is read only");
        assert!(refusal.to_string().contains("orbatlas.toml"), "{refusal}");
    }
    assert_eq!(app.revision(), at);
    assert_eq!(std::fs::read(&file).unwrap(), before);
    let refused = run(&mut app, job).expect_err("already in the store");
    assert!(refused.to_string().contains("already"), "{refused}");
    // Control: restoring write access lets the same job finish, consuming its result only now.
    app.finish_job(id)
        .expect("retried after restoring write access");
    assert!(app.revision().0 > at.0);
    let saved = Project::open(&w.project).unwrap().file.store.notes;
    let said = saved.get(group).expect("the pending notes saved");
    assert!(said
        .iter()
        .any(|note| note.contains("no row of the firmware table")));
    for app in [&app, &w.open()] {
        let notes = app.project(app.revision()).unwrap().notes;
        assert!(said
            .iter()
            .all(|note| notes.contains(&format!("{group}: {note}"))));
    }
    assert!(app.finish_job(id).is_err(), "consumed after saving");
}

#[test]
fn readding_confirmed_firmware_removes_its_previous_warning() {
    let w = World::new("firmware-readd");
    let group = "ps4/firmware/11.00";
    // Control: re-adding an unconfirmed dump still keeps its warning. Only a confirmed add clears it.
    for confirmed in [false, false, true] {
        std::fs::remove_dir_all(w.store.join(group)).unwrap();
        let manifest = w.store.join("MANIFEST.tsv");
        let kept: String = std::fs::read_to_string(&manifest)
            .unwrap()
            .lines()
            .filter(|line| !line.starts_with(&format!("{group}/")))
            .map(|line| format!("{line}\n"))
            .collect();
        std::fs::write(manifest, kept).unwrap();
        if confirmed {
            for entry in std::fs::read_dir(w.s.0.join("dump").join(SYSTEM_LIB)).unwrap() {
                let path = entry.unwrap().path();
                let mut bytes = std::fs::read(&path).unwrap();
                let u16_at =
                    |at| u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()) as usize;
                let phoff = u64::from_le_bytes(bytes[0x20..0x28].try_into().unwrap()) as usize;
                let (size, count) = (u16_at(0x36), u16_at(0x38));
                let param = (0..count)
                    .map(|i| phoff + i * size)
                    .find(|&at| bytes[at..at + 4] == 0x6100_0002u32.to_le_bytes())
                    .map(|at| {
                        u64::from_le_bytes(bytes[at + 8..at + 16].try_into().unwrap()) as usize
                    })
                    .expect("a synthetic module param");
                bytes[param + 0x10..param + 0x14].copy_from_slice(&0x1100_8001u32.to_le_bytes());
                std::fs::write(path, bytes).unwrap();
            }
        }
        let mut app = w.open();
        let (id, progress) = run(
            &mut app,
            Job::AddFirmware {
                dump: w.s.0.join("dump").display().to_string(),
                platform: "ps4".into(),
                firmware: "11.00".into(),
            },
        )
        .expect("started");
        assert!(
            matches!(progress.state, JobState::Succeeded { .. }),
            "{progress:?}"
        );
        app.finish_job(id).expect("finished");
        let saved = Project::open(&w.project).unwrap().file.store.notes;
        assert_eq!(saved.contains_key(group), !confirmed);
        for app in [&app, &w.open()] {
            let notes = app.project(app.revision()).unwrap().notes;
            assert_eq!(
                notes
                    .iter()
                    .any(|note| note.starts_with(&format!("{group}: "))
                        && note.contains("no row of the firmware table")),
                !confirmed,
                "{notes:?}"
            );
        }
    }
}

#[test]
fn firmware_reading_notes_survive_reopening_the_project() {
    let w = World::new("firmware-notes");
    let mut app = w.open();
    let notes = |app: &App| app.project(app.revision()).expect("project").notes;
    let group = "ps4/firmware/9.00";
    assert!(!notes(&app).iter().any(|n| n.contains(group)));
    let (id, progress) = run(
        &mut app,
        Job::AddFirmware {
            dump: w.s.0.join("dump").display().to_string(),
            platform: "ps4".into(),
            firmware: "9.00".into(),
        },
    )
    .expect("started");
    assert!(matches!(progress.state, JobState::Succeeded { .. }));
    assert!(
        Project::open(&w.project)
            .unwrap()
            .file
            .store
            .notes
            .is_empty(),
        "not kept before finish"
    );
    app.finish_job(id).expect("finished");
    let saved = Project::open(&w.project).unwrap().file.store.notes;
    let said = saved.get(group).expect("the dump's notes kept");
    assert!(
        said.iter()
            .any(|n| n.contains("no row of the firmware table")
                && n.contains("firmware given stands")),
        "{said:?}"
    );
    let expected: Vec<_> = said.iter().map(|n| format!("{group}: {n}")).collect();
    for app in [&app, &w.open()] {
        assert!(expected.iter().all(|n| notes(app).contains(n)));
    }
    // A note for a firmware absent from this store is not shown.
    let mut project = Project::open(&w.project).unwrap();
    let absent = "ps5/firmware/8.00";
    project
        .file
        .store
        .notes
        .insert(absent.into(), vec!["absent dump".into()]);
    project.save().unwrap();
    assert!(!notes(&w.open()).iter().any(|n| n.contains(absent)));
    assert!(expected.iter().all(|n| notes(&w.open()).contains(n)));
    // Control: keeping the group but removing its saved notes removes the Project note.
    let mut project = Project::open(&w.project).unwrap();
    project.file.store.notes.clear();
    project.save().unwrap();
    assert!(!notes(&w.open()).iter().any(|n| n.contains(group)));
}
