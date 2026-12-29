// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Synthetic projects and stores: `measure --all` produces exactly what `--check` does, writes
//! only different bytes and retains equal files' bytes and mtimes. Digest diagnostics still
//! identify stale code. Every behaviour has a control; no test reads the owner's store.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use atlas_app::commands::in_project::{in_project, InProject, SYSTEM_LIB};
use atlas_app::commands::{Cache, Io, Locator};
use atlas_format::layout::Family;
use atlas_project::{Project, Store, Tool};

/// Where the image no library is measured from lies in the firmware, and its file name.
const PRIVATE_LIB: &str = "system/priv/lib";
const CALLS_IMAGE: &str = "libSceKernelCalls.sprx";

struct Scratch(atlas_testkit::temp::TempDir);

/// A project over a store of its own (tiny's module and its caller as firmware 11.00's system
/// modules, the caller as the corpus `tinyapps`), libSceTiny measured into it with its corpus.
struct World {
    s: Scratch,
    project: PathBuf,
    store: PathBuf,
}

impl World {
    fn new(name: &str) -> World {
        World::with(name, false)
    }

    /// With `identity`, the identity images (atlas-testkit's identity_a and identity_b, which share
    /// code) below another directory of the firmware too, which no library is measured from.
    fn with(_name: &str, identity: bool) -> World {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("mkdir");
        let s = Scratch(dir);
        let build = s.0.join("build");
        let tiny = atlas_testkit::sce::build(&build.join("tiny"), &[]).expect("tiny.c builds");
        let caller = atlas_testkit::sce::build_caller(&build.join("caller")).expect("caller");
        let lib = s.0.join("dump").join(SYSTEM_LIB);
        std::fs::create_dir_all(&lib).expect("mkdir");
        std::fs::copy(&tiny, lib.join("libSceTiny.sprx")).expect("copy");
        std::fs::copy(&caller, lib.join("libSceTinyCaller.sprx")).expect("copy");
        // An image below another directory of the firmware, which no library is measured from.
        let calls = atlas_testkit::sce::build_kernel_calls(&build.join("calls"), false)
            .expect("kernel_calls.c builds");
        let private = s.0.join("dump").join(PRIVATE_LIB);
        std::fs::create_dir_all(&private).expect("mkdir");
        std::fs::copy(&calls, private.join(CALLS_IMAGE)).expect("copy");
        if identity {
            use atlas_testkit::sce::{build_identity, IdentitySide, Opt};
            for (side, name) in [
                (IdentitySide::A, "identity_a.sprx"),
                (IdentitySide::B, "identity_b.sprx"),
            ] {
                let built = build_identity(&build.join(name), side, false, Opt::O1)
                    .expect("the identity image builds");
                std::fs::copy(built, private.join(name)).expect("copy");
            }
        }
        let apps = s.0.join("apps/APP0001");
        std::fs::create_dir_all(&apps).expect("mkdir");
        std::fs::copy(&caller, apps.join("app.sprx")).expect("copy");
        let store = s.0.join("store");
        let st = Store::init(&store).expect("a store");
        st.add_firmware(
            &s.0.join("dump"),
            "ps4",
            "11.00",
            &atlas_app::commands::store::read_dump,
        )
        .expect("added");
        st.add_callers(
            &s.0.join("apps"),
            Some("tinyapps"),
            None,
            &atlas_app::commands::store::read_title,
        )
        .expect("added");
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
        p.file.store.needs = vec!["ps4/firmware/11.00".into(), "ps4/callers/tinyapps".into()];
        p.save().expect("saved");
        let w = World { s, project, store };
        let (code, _, err) = w.run(InProject {
            library: Some("libSceTiny".into()),
            ..InProject::default()
        });
        assert_eq!(0, code, "{err}");
        // The corpus's files, as `measure --all` makes a corpus's.
        let callee = atlas_format::layout::read_library(&w.measured("ps4/libSceTiny"))
            .expect("the callee reads");
        let corpus = atlas_measure::ceilings::Corpus::scan(
            &w.store.join("ps4/callers/tinyapps"),
            "tinyapps",
        )
        .expect("the corpus");
        let made = atlas_measure::corpus::ingest(
            &callee,
            &atlas_measure::corpus::Request {
                id: "tinyapps",
                corpus: &corpus,
                budget: None,
            },
        )
        .expect("the corpus ingests");
        atlas_app::tiny::write_measured(
            &w.measured("ps4/callers/tinyapps/libSceTiny"),
            &made,
            Family::Corpus,
        )
        .expect("written");
        // The images no library is measured from, given their kernel.json (ATL-88 stage 2).
        let (code, _, err) = w.all(false);
        assert_eq!(0, code, "{err}");
        w
    }

    fn measured(&self, rel: &str) -> PathBuf {
        self.project.join("measured").join(rel)
    }

    /// `measure` in the project as `m` asks: its exit code, its output and its diagnostics.
    fn run(&self, m: InProject) -> (i32, String, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let home = self.s.0.join("home");
        let code = in_project(
            &InProject {
                root: self.project.clone(),
                sweep_cache: Some(self.s.0.join("sweep")),
                ..m
            },
            &Locator {
                home: Some(home.clone()),
                store_var: Some(self.store.clone().into_os_string()),
            },
            Cache::at(&home),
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

    fn all(&self, check: bool) -> (i32, String, String) {
        self.run(InProject {
            check,
            ..InProject::default()
        })
    }

    /// Every file of measured/, by its path there, with its bytes.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        let root = self.project.join("measured");
        let mut todo = vec![root.clone()];
        while let Some(dir) = todo.pop() {
            for e in std::fs::read_dir(&dir).expect("a directory").flatten() {
                let p = e.path();
                if p.is_dir() {
                    todo.push(p);
                } else {
                    let rel = p.strip_prefix(&root).expect("below").display().to_string();
                    out.insert(rel, std::fs::read(&p).expect("read"));
                }
            }
        }
        out
    }

    /// Old, distinctive mtimes make an accidental rewrite observable even on a fast filesystem.
    fn snapshot(&self) -> BTreeMap<String, (Vec<u8>, SystemTime)> {
        self.files()
            .into_iter()
            .map(|(rel, bytes)| {
                let path = self.measured(&rel);
                std::fs::File::open(&path)
                    .expect("open")
                    .set_times(
                        std::fs::FileTimes::new()
                            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000)),
                    )
                    .expect("set mtime");
                (
                    rel,
                    (
                        bytes,
                        std::fs::metadata(path)
                            .expect("metadata")
                            .modified()
                            .expect("mtime"),
                    ),
                )
            })
            .collect()
    }

    fn assert_kept(&self, before: &BTreeMap<String, (Vec<u8>, SystemTime)>) {
        for (rel, (bytes, mtime)) in before {
            let path = self.measured(rel);
            assert_eq!(std::fs::read(&path).expect("read"), *bytes, "{rel}: bytes");
            assert_eq!(
                std::fs::metadata(path)
                    .expect("metadata")
                    .modified()
                    .expect("mtime"),
                *mtime,
                "{rel}: mtime"
            );
        }
    }

    fn assert_current(&self) {
        let (code, _, err) = self.all(true);
        assert_eq!(0, code, "{err}");
    }

    fn assert_no_op(&self) {
        let before = self.snapshot();
        let project_file = self.project.join("orbatlas.toml");
        let toml = std::fs::read(&project_file).expect("toml");
        std::fs::File::open(&project_file)
            .expect("open toml")
            .set_times(
                std::fs::FileTimes::new()
                    .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000)),
            )
            .expect("set toml mtime");
        let mtime = std::fs::metadata(&project_file)
            .expect("metadata")
            .modified()
            .expect("mtime");
        let (code, out, err) = self.all(false);
        assert_eq!(0, code, "{err}");
        assert!(written(&err).is_empty(), "{err}");
        let generated = before
            .keys()
            .filter(|rel| rel.as_str() != "README.md")
            .count();
        assert!(
            out.contains(&format!("0 file(s) written, {generated} kept")),
            "{out}"
        );
        self.assert_kept(&before);
        assert_eq!(std::fs::read(&project_file).expect("toml"), toml);
        assert_eq!(
            std::fs::metadata(project_file)
                .expect("metadata")
                .modified()
                .expect("mtime"),
            mtime
        );
    }

    /// Only files with different bytes were reported as written; equal files retained their mtime.
    fn assert_changed(
        &self,
        before: &BTreeMap<String, (Vec<u8>, SystemTime)>,
        err: &str,
    ) -> Vec<String> {
        let after = self.files();
        let changed: Vec<String> = after
            .iter()
            .filter(|(rel, bytes)| before.get(*rel).map(|(b, _)| b) != Some(*bytes))
            .map(|(rel, _)| rel.clone())
            .collect();
        assert!(!changed.is_empty(), "changed input gave no changed files");
        assert_eq!(written(err), changed, "{err}");
        self.assert_kept(
            &before
                .iter()
                .filter(|(rel, _)| !changed.contains(rel))
                .map(|(rel, value)| (rel.clone(), value.clone()))
                .collect(),
        );
        self.assert_current();
        changed
    }

    /// Every file of `kind` written at another digest, as other code of its kind would have left it.
    fn stale(&self, kinds: &[&str]) -> Vec<String> {
        let mut planted = Vec::new();
        for (rel, _) in self.files() {
            let kind = Path::new(&rel)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !kinds.contains(&kind.as_str()) || rel.contains("hardware/") {
                continue;
            }
            let path = self.measured(&rel);
            let text = std::fs::read_to_string(&path).expect("read");
            let digest = atlas_format::layout::recorded_digest(&path).expect("a digest");
            std::fs::write(&path, text.replacen(&digest, &"f".repeat(64), 1)).expect("planted");
            planted.push(rel);
        }
        planted
    }
}

/// The files `measure --all` said it wrote, by their path below measured/.
fn written(err: &str) -> Vec<String> {
    let mut out: Vec<String> = err
        .lines()
        .filter_map(|l| l.strip_prefix("measure: "))
        .filter_map(|p| p.split_once("/measured/").map(|(_, rel)| rel.to_string()))
        .collect();
    out.sort();
    out
}

/// A warm no-op run and its check over the largest synthetic project in this suite. Keep the
/// timings visible for the before/after comparison; a changed output is covered by the tests below.
#[test]
fn no_op_all_and_check_wall_time() {
    let w = World::with("timing", true);
    let private = w.store.join("ps4/firmware/11.00").join(PRIVATE_LIB);
    for n in 0..32 {
        std::fs::copy(
            private.join(CALLS_IMAGE),
            private.join(format!("extra{n:02}.sprx")),
        )
        .expect("synthetic image copied");
    }
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    let before = w.files();
    for check in [false, true] {
        let start = std::time::Instant::now();
        let (code, out, err) = w.all(check);
        let elapsed = start.elapsed();
        assert_eq!(0, code, "{err}");
        assert_eq!(w.files(), before);
        assert!(written(&err).is_empty(), "{err}");
        if !check {
            assert!(out.contains("0 file(s) written"), "{out}");
        }
        eprintln!(
            "TIMING: {} files, --all check={check}: {elapsed:.6?}",
            before.len()
        );
    }
}

/// A firmware selected through store.needs changes the generated bytes even at the same measuring
/// digest. The control keeps every byte and mtime when the selected firmware is unchanged.
#[test]
fn a_firmware_change_rewrites_only_that_platforms_changed_files() {
    let w = World::new("firmware");
    let tiny = atlas_testkit::sce::build_ps5(&w.s.0.join("build5/tiny"), &[]).expect("PS5 tiny");
    let caller =
        atlas_testkit::sce::build_caller_ps5(&w.s.0.join("build5/caller")).expect("PS5 caller");
    let dump = w.s.0.join("dump5");
    let lib = dump.join(SYSTEM_LIB);
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::copy(tiny, lib.join("libSceTiny.sprx")).expect("copy");
    std::fs::copy(caller, lib.join("libSceTinyCaller.sprx")).expect("copy");
    let store = Store::open(&w.store).expect("store");
    for firmware in ["7.00", "13.60"] {
        store
            .add_firmware(
                &dump,
                "ps5",
                firmware,
                &atlas_app::commands::store::read_dump,
            )
            .expect("firmware");
    }
    let mut project = Project::open(&w.project).expect("project");
    project.file.store.needs.push("ps5/firmware/7.00".into());
    project.save().expect("save");
    let (code, _, err) = w.run(InProject {
        library: Some("libSceTiny".into()),
        platform: Some("ps5".into()),
        ..InProject::default()
    });
    assert_eq!(0, code, "{err}");
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    w.assert_current();
    w.assert_no_op();
    let before = w.snapshot();
    project
        .file
        .store
        .needs
        .retain(|g| g != "ps5/firmware/7.00");
    project.file.store.needs.push("ps5/firmware/13.60".into());
    project.save().expect("save");
    let (code, _, err) = w.all(true);
    assert_eq!(1, code, "the changed firmware must be observable: {err}");
    assert!(err.contains("not what its inputs give now"), "{err}");
    w.assert_kept(&before);
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    let changed = w.assert_changed(&before, &err);
    assert!(
        changed.iter().all(|rel| rel.starts_with("ps5/")),
        "{changed:?}"
    );
    assert!(changed.contains(&"ps5/libSceTiny/core.json".to_string()));
    assert!(changed.contains(&"ps5/identity/classes.json".to_string()));
    let doc =
        atlas_format::layout::read_library(&w.measured("ps5/libSceTiny")).expect("measurement");
    assert_eq!(doc["image"]["firmware"], "13.60");
}

/// Replacing a library, private image or corpus image must reach the same producer as --check.
/// Writing the same input bytes back is the control: every output byte and mtime stays put.
#[test]
fn replaced_images_are_remeasured_even_with_current_digests() {
    let w = World::new("replacement");
    for rel in [
        format!("ps4/firmware/11.00/{PRIVATE_LIB}/{CALLS_IMAGE}"),
        format!("ps4/firmware/11.00/{SYSTEM_LIB}/libSceTiny.sprx"),
        "ps4/callers/tinyapps/APP0001/app.sprx".to_string(),
    ] {
        let image = w.store.join(&rel);
        let bytes = std::fs::read(&image).expect("synthetic image");
        std::fs::write(&image, &bytes).expect("same bytes");
        w.assert_no_op();
        let before = w.snapshot();
        // A valid image with a different SHA-256: its loadable segments are unchanged.
        let mut replacement = bytes;
        replacement.extend_from_slice(b"synthetic replacement");
        std::fs::write(&image, replacement).expect("replace");
        let (code, _, err) = w.all(true);
        assert_eq!(1, code, "{rel}: {err}");
        assert!(err.contains("not what its inputs give now"), "{rel}: {err}");
        w.assert_kept(&before);
        let (code, _, err) = w.all(false);
        assert_eq!(0, code, "{rel}: {err}");
        let changed = w.assert_changed(&before, &err);
        let expected = if rel.contains("/callers/") {
            "ps4/callers/tinyapps/libSceTiny/core.json".to_string()
        } else if rel.contains(PRIVATE_LIB) {
            format!("ps4/images/{CALLS_IMAGE}/kernel.json")
        } else {
            "ps4/libSceTiny/core.json".to_string()
        };
        assert!(changed.contains(&expected), "{rel}: {changed:?}");
    }
}

/// Both pinned tables live under the fixture's home. A different pin/table changes the kernel
/// library's provenance; unrelated files stay equal. Keeping the pin is the no-op control.
#[test]
fn a_changed_pinned_freebsd_table_rewrites_affected_files() {
    let w = World::new("freebsd");
    let kernel =
        atlas_testkit::sce::build_exporting_as(&w.s.0.join("kernel"), &[], &[], "libkernel")
            .expect("kernel");
    std::fs::copy(
        kernel,
        w.store
            .join("ps4/firmware/11.00")
            .join(SYSTEM_LIB)
            .join("libkernel.sprx"),
    )
    .expect("copy");
    let mut project = Project::open(&w.project).expect("project");
    for (n, prototype) in [(1, "int synthetic(void)"), (2, "int synthetic(int arg)")] {
        let commit = n.to_string().repeat(40);
        let tree = atlas_project::pins::Tree {
            name: "11".into(),
            commit: commit.clone(),
            source: "synthetic".into(),
        };
        let table = Cache::at(&w.s.0.join("home"))
            .freebsd(&tree)
            .join("sys/kern/syscalls.master");
        std::fs::create_dir_all(table.parent().expect("parent")).expect("mkdir");
        std::fs::write(table, format!("73 AUE_NULL STD {{ {prototype}; }}\n"))
            .expect("synthetic table");
        project.file.pins.insert(
            "freebsd-11".into(),
            atlas_project::Pin {
                source: tree.source,
                commit: Some(commit),
                ..atlas_project::Pin::default()
            },
        );
        project.save().expect("save");
        if n == 1 {
            let (code, _, err) = w.run(InProject {
                library: Some("libkernel".into()),
                ..InProject::default()
            });
            assert_eq!(0, code, "{err}");
            let (code, _, err) = w.all(false);
            assert_eq!(0, code, "{err}");
            w.assert_current();
            w.assert_no_op();
        }
    }
    let before = w.snapshot();
    let (code, _, err) = w.all(true);
    assert_eq!(1, code, "{err}");
    w.assert_kept(&before);
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    let changed = w.assert_changed(&before, &err);
    assert!(
        changed.iter().all(|rel| rel.starts_with("ps4/libkernel/")),
        "{changed:?}"
    );
    let text = std::fs::read_to_string(w.measured("ps4/libkernel/core.json")).expect("core");
    assert!(text.contains(&"2".repeat(12)), "new FreeBSD pin absent");
}

/// A late corpus failure discards already generated library files and leaves TOML unchanged.
/// An orphan is also a failure, reported and retained; removing both faults permits the writes.
#[test]
fn a_mid_run_failure_and_an_orphan_leave_everything_unchanged() {
    let w = World::new("atomic");
    std::fs::write(w.measured("README.md"), "a person's notes\n").expect("readme");
    w.assert_no_op();
    let mut project = Project::open(&w.project).expect("project");
    project.file.orbatlas.measuring_digest = "0".repeat(64);
    project.save().expect("pending digest update");
    let core = w.measured("ps4/libSceTiny/core.json");
    let bytes = std::fs::read_to_string(&core).expect("core");
    std::fs::write(&core, format!("{bytes} \n")).expect("changed output");
    let callers = w.store.join("ps4/callers/tinyapps");
    let hidden = callers.with_file_name("hidden-callers");
    std::fs::rename(&callers, &hidden).expect("withhold corpus");
    let before = w.snapshot();
    let project_file = w.project.join("orbatlas.toml");
    let toml = std::fs::read(&project_file).expect("toml");
    let toml_mtime = std::fs::metadata(&project_file)
        .expect("metadata")
        .modified()
        .expect("mtime");
    let (code, _, err) = w.all(false);
    assert_eq!(1, code, "{err}");
    assert!(
        written(&err).contains(&"ps4/libSceTiny/core.json".into()),
        "must fail after staging a changed file: {err}"
    );
    assert!(err.contains("the run failed"), "{err}");
    w.assert_kept(&before);
    assert_eq!(std::fs::read(&project_file).expect("toml"), toml);
    assert_eq!(
        std::fs::metadata(&project_file)
            .expect("metadata")
            .modified()
            .expect("mtime"),
        toml_mtime
    );
    std::fs::rename(hidden, callers).expect("restore corpus");

    let orphan = w.measured("ps4/orphan.json");
    std::fs::write(&orphan, "synthetic orphan").expect("orphan");
    let before = w.snapshot();
    for check in [true, false] {
        let (code, _, err) = w.all(check);
        assert_eq!(1, code, "{err}");
        assert!(
            err.contains("ps4/orphan.json: nothing measure --all regenerates gives this file"),
            "{err}"
        );
        w.assert_kept(&before);
        assert_eq!(std::fs::read(&project_file).expect("toml"), toml);
        assert_eq!(
            std::fs::metadata(&project_file)
                .expect("metadata")
                .modified()
                .expect("mtime"),
            toml_mtime
        );
    }
    std::fs::remove_file(orphan).expect("remove planted orphan");
    let before = w.snapshot();
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    assert_eq!(
        w.assert_changed(&before, &err),
        ["ps4/libSceTiny/core.json"]
    );
    assert_eq!(
        Project::open(&w.project)
            .expect("project")
            .file
            .orbatlas
            .measuring_digest,
        atlas_measure::ingest::MEASURING_DIGEST
    );
    w.assert_no_op();
}

/// --out uses the same byte comparison against its own destination. Equal bytes retain their
/// mtime; the control repairs different bytes even though their measuring digest is current.
#[test]
fn an_output_directory_compares_every_file_and_keeps_equal_files_untouched() {
    let w = World::new("out");
    let before = w.snapshot();
    let out = w.s.0.join("elsewhere/measured");
    let request = InProject {
        out: Some(out.clone()),
        ..InProject::default()
    };
    let (code, _, err) = w.run(request.clone());
    assert_eq!(0, code, "{err}");
    let core = out.join("ps4/libSceTiny/core.json");
    let bytes = std::fs::read(&core).expect("core");
    let mtime = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    std::fs::File::open(&core)
        .expect("open")
        .set_times(std::fs::FileTimes::new().set_modified(mtime))
        .expect("mtime");
    let (code, output, err) = w.run(request.clone());
    assert_eq!(0, code, "{err}");
    assert!(output.contains("0 file(s) written"), "{output}");
    assert_eq!(
        std::fs::metadata(&core)
            .expect("metadata")
            .modified()
            .expect("mtime"),
        mtime
    );
    assert_eq!(std::fs::read(&core).expect("core"), bytes);
    let mut planted = bytes.clone();
    planted.push(b' ');
    std::fs::write(&core, planted).expect("plant different bytes");
    let (code, _, err) = w.run(InProject {
        check: true,
        ..request.clone()
    });
    assert_eq!(1, code, "{err}");
    let (code, _, err) = w.run(request.clone());
    assert_eq!(0, code, "{err}");
    assert_eq!(written(&err), ["ps4/libSceTiny/core.json"]);
    assert_eq!(std::fs::read(&core).expect("core"), bytes);
    let (code, _, err) = w.run(InProject {
        check: true,
        ..request
    });
    assert_eq!(0, code, "{err}");
    w.assert_kept(&before);
}

/// A change of one kind's code (its files at another digest) makes `measure --all` write that
/// kind's files and keep every other byte for byte; with every file equal it writes nothing.
/// The control: every file at another digest (a change of the code every kind is made from) is
/// written whole.
#[test]
fn measure_all_makes_again_only_the_files_of_the_kind_whose_digest_moved() {
    let w = World::new("one-kind");
    let before = w.files();
    assert!(before.len() >= 8, "{:?}", before.keys());
    // Every file equal: nothing written.
    let (code, out, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    assert_eq!(written(&err), Vec::<String>::new(), "{err}");
    assert!(out.contains("0 file(s) written"), "{out}");
    assert_eq!(w.files(), before);

    let planted = w.stale(&["values"]);
    assert_eq!(
        planted,
        vec![
            "ps4/callers/tinyapps/libSceTiny/values.json".to_string(),
            "ps4/libSceTiny/values.json".to_string()
        ]
    );
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    assert_eq!(written(&err), planted, "{err}");
    let after = w.files();
    for (rel, bytes) in &before {
        assert!(after.get(rel) == Some(bytes), "{rel}: not as it was");
    }
    assert_eq!(after.len(), before.len());

    // The control: every kind stale, every file written.
    let every: Vec<&str> = atlas_format::layout::LIBRARY_KINDS.to_vec();
    let planted = w.stale(&every);
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    let mut want: Vec<String> = planted;
    want.sort();
    assert_eq!(written(&err), want, "{err}");
    assert_eq!(w.files(), before);
}

/// `--check` says a file at another digest stale, naming both digests, and writes nothing. The
/// control: with every file current it passes.
#[test]
fn measure_all_check_catches_a_stale_file() {
    let w = World::new("check");
    let (code, out, err) = w.all(true);
    assert_eq!(0, code, "{err}");
    assert!(out.contains("each what its inputs give now"), "{out}");
    let planted = w.stale(&["gates"]);
    let before = w.files();
    let (code, _, err) = w.all(true);
    assert_eq!(1, code, "{err}");
    for rel in &planted {
        assert!(
            err.lines().any(|l| l.contains(&format!(
                "measured/{rel}: stale: made at digest {}",
                "f".repeat(64)
            ))),
            "{rel}: {err}"
        );
    }
    assert!(
        err.contains(&format!("{} difference(s) or failure(s)", planted.len())),
        "{err}"
    );
    assert_eq!(w.files(), before, "--check wrote");
}

/// ATL-88 stage 2: a change of the kernel kind's code (its files at another digest) makes
/// `measure --all` write the kernel.json files alone, a library's and each image's alike, and keep
/// every other file byte for byte; a corpus has no kernel file. The control: a change of the code
/// core is made from (core's files at another digest) writes core.json and leaves every
/// kernel.json, which is not made from core's file.
#[test]
fn a_change_of_the_kernel_kinds_code_writes_kernel_json_alone() {
    let w = World::new("kernel");
    let before = w.files();
    assert!(
        before.contains_key("ps4/libSceTiny/kernel.json"),
        "{:?}",
        before.keys()
    );
    assert!(!before
        .keys()
        .any(|k| k.starts_with("ps4/callers/") && k.ends_with("kernel.json")));
    let planted = w.stale(&["kernel"]);
    assert_eq!(
        planted,
        vec![
            format!("ps4/images/{CALLS_IMAGE}/kernel.json"),
            "ps4/images/libSceTinyCaller.sprx/kernel.json".to_string(),
            "ps4/libSceTiny/kernel.json".to_string(),
        ]
    );
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    assert_eq!(written(&err), planted, "{err}");
    assert_eq!(w.files(), before);

    // The control.
    let planted = w.stale(&["core"]);
    assert!(
        planted.contains(&"ps4/libSceTiny/core.json".to_string()),
        "{planted:?}"
    );
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    assert_eq!(written(&err), planted, "{err}");
    assert!(!written(&err).iter().any(|f| f.ends_with("kernel.json")));
    assert_eq!(w.files(), before);
}

/// decision-31 (ATL-100.5, layout (e)): `measure --all` gives the platform's identity files, the
/// class file, the library's of the image it is measured from and each other image's, held to one
/// another, and `--check` holds them. A change of the identity kind's code (its files at another
/// digest) writes those files alone and keeps every other byte for byte. The controls: one file
/// taken away is missing to `--check` and is the one file `measure --all` writes, every other
/// identity file made again the same; a file planted beside them is given by nothing.
#[test]
fn measure_all_gives_the_identity_files_and_a_change_of_its_code_writes_them_alone() {
    let w = World::new("identity");
    let before = w.files();
    let root = w.measured("ps4");
    let identity = atlas_format::identity::every(&root);
    assert_eq!(
        identity,
        [
            "identity/classes.json".to_string(),
            format!("images/{CALLS_IMAGE}/identity.json"),
            "images/libSceTinyCaller.sprx/identity.json".to_string(),
            "libSceTiny/identity.json".to_string(),
        ]
    );
    assert_eq!(atlas_format::validate::check_identity_root(&root), vec![]);
    let tiny =
        atlas_format::identity::read(&atlas_format::identity::library_file(&root, "libSceTiny"))
            .expect("reads back");
    assert_eq!(tiny["identity"]["image"], "libSceTiny.sprx");
    let (code, out, err) = w.all(true);
    assert_eq!(0, code, "{err}");
    assert!(out.contains("each what its inputs give now"), "{out}");

    let planted = w.stale(&["identity", "classes"]);
    let mut want: Vec<String> = identity.iter().map(|r| format!("ps4/{r}")).collect();
    want.sort();
    assert_eq!(planted, want);
    let (code, _, err) = w.all(true);
    assert_eq!(1, code, "{err}");
    assert!(
        err.contains("ps4/identity/classes.json: stale: made at digest ffff"),
        "{err}"
    );
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    assert_eq!(written(&err), want, "{err}");
    assert_eq!(w.files(), before);

    // The controls.
    let gone = w.measured("ps4/libSceTiny/identity.json");
    std::fs::remove_file(&gone).expect("removed");
    let (code, _, err) = w.all(true);
    assert_eq!(1, code, "{err}");
    assert!(
        err.contains("ps4/libSceTiny/identity.json: stale: made at digest none"),
        "{err}"
    );
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    assert_eq!(
        written(&err),
        ["ps4/libSceTiny/identity.json".to_string()],
        "{err}"
    );
    assert_eq!(w.files(), before);
    let stray = w.measured("ps4/images/libSceNone.sprx");
    std::fs::create_dir_all(&stray).expect("mkdir");
    std::fs::copy(
        w.measured(&format!("ps4/images/{CALLS_IMAGE}/identity.json")),
        stray.join("identity.json"),
    )
    .expect("copy");
    let (code, _, err) = w.all(true);
    assert_eq!(1, code, "{err}");
    assert!(
        err.contains(
            "libSceNone.sprx/identity.json: nothing measure --all regenerates gives this file"
        ),
        "{err}"
    );
    std::fs::remove_dir_all(&stray).expect("removed");
    // An image the store's firmware gains is read into the classes: its kernel.json and its
    // identity.json are written, and the class file made again.
    let added = w.store.join("ps4/firmware/11.00").join(PRIVATE_LIB);
    let built = atlas_testkit::sce::build_identity(
        &w.s.0.join("build/added"),
        atlas_testkit::sce::IdentitySide::A,
        false,
        atlas_testkit::sce::Opt::O1,
    )
    .expect("the identity image builds");
    std::fs::copy(built, added.join("identity_a.sprx")).expect("copy");
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    let made = written(&err);
    for f in [
        "ps4/images/identity_a.sprx/kernel.json",
        "ps4/images/identity_a.sprx/identity.json",
    ] {
        assert!(made.contains(&f.to_string()), "{f}: {made:?}");
    }
    assert_eq!(
        atlas_format::validate::check_identity_root(&root),
        vec![],
        "{made:?}"
    );
}

/// ATL-88 stage 2 (owner 2026-10-18): every image of the firmware that no library is measured from,
/// below any directory of it, has its `images/<image>/kernel.json`: its record, of the image as the
/// store holds it, and `--check` holds it. The controls: the image a library is measured from has
/// none (its record is the library's kernel.json); an image's file taken away is missing to
/// `--check`; and a file of an image the store does not hold is given by nothing.
#[test]
fn an_image_no_library_reads_gets_its_kernel_json() {
    let w = World::new("images");
    let files = w.files();
    let images: Vec<&String> = files
        .keys()
        .filter(|k| k.starts_with("ps4/images/") && k.ends_with("/kernel.json"))
        .collect();
    assert_eq!(
        images,
        [
            &format!("ps4/images/{CALLS_IMAGE}/kernel.json"),
            &"ps4/images/libSceTinyCaller.sprx/kernel.json".to_string(),
        ]
    );
    let doc = atlas_format::image_kernel::read(&w.measured(&format!("ps4/images/{CALLS_IMAGE}")))
        .expect("reads back");
    assert_eq!(atlas_format::validate::check_image(&doc), vec![]);
    let held = w
        .store
        .join("ps4/firmware/11.00")
        .join(PRIVATE_LIB)
        .join(CALLS_IMAGE);
    assert_eq!(doc["kernel"]["image"], CALLS_IMAGE);
    assert_eq!(
        doc["kernel"]["sha256"],
        atlas_shared::sha256(&std::fs::read(&held).expect("the store's image"))
    );
    assert!(
        doc["kernel"]["stubs"]["found"]
            .as_array()
            .is_some_and(|f| !f.is_empty()),
        "{doc}"
    );
    let (code, out, err) = w.all(true);
    assert_eq!(0, code, "{err}");
    assert!(out.contains("each what its inputs give now"), "{out}");

    // The controls.
    assert!(!files
        .keys()
        .any(|k| k.starts_with("ps4/images/libSceTiny.sprx")));
    let tiny = w.measured("ps4/libSceTiny/kernel.json");
    let text = std::fs::read_to_string(&tiny).expect("read");
    assert!(text.contains("\"image\": \"libSceTiny.sprx\""), "{text}");
    let gone = w.measured(&format!("ps4/images/{CALLS_IMAGE}/kernel.json"));
    std::fs::remove_file(&gone).expect("removed");
    let (code, _, err) = w.all(true);
    assert_eq!(1, code, "{err}");
    assert!(
        err.contains(&format!(
            "{CALLS_IMAGE}/kernel.json: stale: made at digest none"
        )),
        "{err}"
    );
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    assert_eq!(
        written(&err),
        [format!("ps4/images/{CALLS_IMAGE}/kernel.json")],
        "{err}"
    );
    assert_eq!(w.files(), files);
    let stray = w.measured("ps4/images/libSceNone.sprx");
    std::fs::create_dir_all(&stray).expect("mkdir");
    std::fs::copy(
        w.measured(&format!("ps4/images/{CALLS_IMAGE}/kernel.json")),
        stray.join("kernel.json"),
    )
    .expect("copy");
    let (code, _, err) = w.all(true);
    assert_eq!(1, code, "{err}");
    assert!(
        err.contains(
            "libSceNone.sprx/kernel.json: nothing measure --all regenerates gives this file"
        ),
        "{err}"
    );
}

/// `images/` is never measured as a library: `measure --all` over a root holding it measures the one
/// library and no other, and `--library images` finds no such library in the store. The control:
/// `--library libSceTiny` measures it.
#[test]
fn measure_all_never_takes_images_for_a_library() {
    let w = World::new("not-a-library");
    let planted = w.stale(&["core"]);
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    // Only the library's and its corpus's core.json, nothing of images/ made or refused.
    assert_eq!(written(&err), planted, "{err}");
    assert!(!err.contains("images/core.json"), "{err}");
    let (code, _, err) = w.run(InProject {
        library: Some("images".into()),
        check: true,
        ..InProject::default()
    });
    assert_eq!(1, code, "{err}");
    assert!(err.contains("images: no image of the store"), "{err}");
    // The control.
    let (code, _, err) = w.run(InProject {
        library: Some("libSceTiny".into()),
        check: true,
        ..InProject::default()
    });
    assert_eq!(0, code, "{err}");
}

/// `identity` (ATL-100.5) lists what the identity files say: every class, a line each with its
/// first member; an image's functions with their class and level against the first member, the
/// references that keep one from the level above, or where one jumps; a class's members by level.
/// The controls: a class the file does not hold is refused, and so is a listing over files that do
/// not hold to one another (a member's file taken away).
#[test]
fn identity_lists_the_classes_and_an_images_functions() {
    use atlas_app::commands::identity::{identity, Listing};
    let w = World::with("listing", true);
    let listing = |l: Listing| {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = identity(
            &Listing {
                measured: Some(w.project.join("measured")),
                ..l
            },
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
    };
    let doc =
        atlas_format::identity::read(&atlas_format::identity::classes_file(&w.measured("ps4")))
            .expect("the class file");
    let classes = doc["identity"]["classes"]
        .as_array()
        .expect("classes")
        .len();
    assert!(classes > 0, "identity_a and identity_b share code");
    let (code, out, err) = listing(Listing::default());
    assert_eq!(0, code, "{err}");
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines[0].starts_with("ps4 firmware 11.00: "), "{out}");
    assert_eq!(lines.len(), 1 + classes, "{out}");
    assert!(lines[1].starts_with("class 0: identity_a.sprx 0x"), "{out}");
    let (code, out, err) = listing(Listing {
        image: Some("identity_b.sprx".into()),
        ..Listing::default()
    });
    assert_eq!(0, code, "{err}");
    assert!(out.starts_with("identity_b.sprx: "), "{out}");
    assert!(out.contains(" identical to identity_a.sprx 0x"), "{out}");
    assert!(
        out.contains(" same-instructions to identity_a.sprx 0x"),
        "{out}"
    );
    assert!(out.contains("  at +0x"), "{out}");
    let (code, out, err) = listing(Listing {
        class: Some(0),
        ..Listing::default()
    });
    assert_eq!(0, code, "{err}");
    assert!(out.starts_with("class 0: "), "{out}");
    assert!(
        out.lines()
            .nth(1)
            .is_some_and(|l| l.starts_with("  first identity_a.sprx ")),
        "{out}"
    );
    // The controls.
    let (code, _, err) = listing(Listing {
        class: Some(classes as u64),
        ..Listing::default()
    });
    assert_eq!(1, code, "{err}");
    assert!(err.contains(&format!("no class {classes}")), "{err}");
    std::fs::remove_file(w.measured("ps4/images/identity_b.sprx/identity.json")).expect("removed");
    let (code, _, err) = listing(Listing::default());
    assert_eq!(1, code);
    assert!(err.starts_with("FAILED"), "{err}");
}

/// atl-107.87: `measure --all` gives each library its reach file, and a change of that kind's code
/// (its file at another digest, or none, as a measured/ made before the kind) writes it alone;
/// `--kind reach` does the same without measuring anything else, and records this orbatlas's
/// digest. The controls: with another kind's file stale too, `--kind reach` leaves that file and
/// the recorded digest as they were and names it; a library whose image is gone fails; no other
/// kind is made alone.
#[test]
fn a_librarys_reach_file_is_made_with_the_rest_and_alone() {
    let w = World::new("reach");
    let rel = "ps4/libSceTiny/reach.json".to_string();
    let before = w.files();
    assert!(before.contains_key(&rel), "{:?}", before.keys());
    let doc = atlas_format::reach::read(&w.measured(&rel)).expect("reads back");
    let record = atlas_format::reach::Reach::of(&doc["reach"]).expect("typed");
    assert_eq!(record.image, "libSceTiny.sprx");
    assert!(record.counts.exports > 0);

    let digest = || {
        let project = Project::open(&w.project).expect("opens");
        project.file.orbatlas.measuring_digest
    };
    let older = || {
        let mut project = Project::open(&w.project).expect("opens");
        project.file.orbatlas.measuring_digest = "0".repeat(64);
        project.save().expect("saved");
    };
    let current = digest();
    let alone = |check: bool| {
        w.run(InProject {
            kind: Some("reach".into()),
            check,
            ..InProject::default()
        })
    };
    for all in [true, false] {
        for gone in [true, false] {
            if gone {
                std::fs::remove_file(w.measured(&rel)).expect("removed");
            } else {
                assert_eq!(w.stale(&["reach"]), [rel.as_str()]);
            }
            older();
            for (code, _, err) in [w.all(true), alone(true)] {
                assert_eq!(1, code, "{err}");
                assert!(err.contains(&format!("{rel}: stale: made at")), "{err}");
            }
            let (code, _, err) = if all { w.all(false) } else { alone(false) };
            assert_eq!(0, code, "{err}");
            assert_eq!(written(&err), [rel.as_str()], "{err}");
            assert_eq!(w.files(), before);
            assert_eq!(digest(), current);
        }
    }
    let (code, out, err) = alone(true);
    assert_eq!(0, code, "{err}");
    assert!(out.contains("1 file(s), each what its inputs give now"));

    // The controls.
    let stale = w.stale(&["reach", "gates"]);
    assert_eq!(stale.len(), 2, "{stale:?}");
    older();
    let (code, _, err) = alone(false);
    assert_eq!(0, code, "{err}");
    assert_eq!(written(&err), [rel.as_str()], "{err}");
    assert!(
        err.contains("1 other file(s)") && err.contains("libSceTiny/gates.json"),
        "{err}"
    );
    assert_eq!(digest(), "0".repeat(64));
    let (code, _, err) = w.run(InProject {
        kind: Some("gates".into()),
        ..InProject::default()
    });
    assert_eq!(2, code, "{err}");
    let image = w
        .store
        .join("ps4/firmware/11.00")
        .join(SYSTEM_LIB)
        .join("libSceTiny.sprx");
    std::fs::remove_file(image).expect("removed");
    let (code, _, err) = alone(false);
    assert_eq!(1, code, "{err}");
    assert!(err.contains(&format!("{rel}: ")), "{err}");
    assert!(w.measured(&rel).is_file());
}

/// atl-107.87: an import takes as many registers as its measured ceiling allows, so a reach file
/// follows the `core` files of the libraries it imports from. The caller's own second argument is
/// still in its register at a call of a function of one parameter: with that ceiling it is followed
/// completely, with a higher one it is handed on. `--check` names the caller's file, and no other,
/// where the ceiling is another; `measure
/// --all` makes the reach files after the `core` files, from what it just measured; `--kind reach`
/// makes none from a `core` file of other code; and none is made where a library failed.
#[test]
fn a_reach_file_follows_the_ceilings_of_what_it_imports() {
    let w = World::new("ceilings");
    let caller = atlas_testkit::sce::build_leftover_caller(&w.s.0.join("leftover"))
        .expect("the caller builds");
    let lib = w.store.join("ps4/firmware/11.00").join(SYSTEM_LIB);
    std::fs::copy(&caller, lib.join("libSceTinyCaller.sprx")).expect("copy");
    let (code, _, err) = w.run(InProject {
        library: Some("libSceTinyCaller".into()),
        ..InProject::default()
    });
    assert_eq!(0, code, "{err}");
    // It was an image no library is measured from.
    std::fs::remove_dir_all(w.measured("ps4/images/libSceTinyCaller.sprx")).expect("removed");
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    w.assert_current();
    let before = w.files();
    let rel = "ps4/libSceTinyCaller/reach.json";
    let core = w.measured("ps4/libSceTiny/core.json");
    let nid = atlas_shared::nid("sceTinyTakesPath");
    let keeps = atlas_shared::nid("sceTinyCallerKeeps");
    let read = || {
        let doc = atlas_format::reach::read(&w.measured(rel)).expect("reads back");
        let record = atlas_format::reach::Reach::of(&doc["reach"]).expect("typed");
        let ceiling = record.ceilings["libSceTiny"].get(&nid).copied();
        let mut functions = record.functions.into_iter();
        let f = functions.find(|f| f.nids.contains(&keeps)).expect("listed");
        let second = f
            .arguments
            .into_iter()
            .find(|a| a.arg == 1)
            .expect("listed");
        let handed: Vec<u8> = second.handed.iter().map(|h| h.parameter).collect();
        (ceiling, second.is_whole(), handed)
    };
    // Written by the ingest from the caller's runs, on the basis that counts.
    assert_eq!(read(), (Some(1), true, vec![]));

    let alone = |check: bool| {
        w.run(InProject {
            kind: Some("reach".into()),
            check,
            ..InProject::default()
        })
    };
    let plant = |key: &str, value: serde_json::Value| {
        let text = std::fs::read_to_string(&core).expect("read");
        let mut doc: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        match key {
            "digest" => doc[key] = value,
            _ => doc["functions"][&nid]["arity"]["ceiling"][key] = value,
        }
        std::fs::write(&core, atlas_format::render::render(&doc)).expect("planted");
    };
    plant("value", serde_json::json!(2));
    let (code, _, err) = alone(true);
    assert_eq!(1, code, "{err}");
    assert!(err.contains(&format!("{rel}: not what its inputs give")));
    assert!(!err.contains("libSceTiny/reach.json"), "{err}");
    let (code, _, err) = alone(false);
    assert_eq!(0, code, "{err}");
    assert_eq!(written(&err), [rel]);
    assert_eq!(read(), (Some(2), false, vec![1]));

    // The measurement is made first: one run puts both back.
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    assert_eq!(written(&err), ["ps4/libSceTiny/core.json", rel]);
    assert_eq!(w.files(), before);

    // A core file of other code.
    plant("digest", serde_json::json!("0".repeat(64)));
    for check in [true, false] {
        let (code, _, err) = alone(check);
        assert_eq!(1, code, "{err}");
        assert!(err.contains("libSceTiny/core.json: not what this orbatlas measures"));
        assert!(written(&err).is_empty());
    }
    let (code, _, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    assert_eq!(w.files(), before);

    // A library whose measurement fails: the reach files stay as they are.
    std::fs::remove_file(lib.join("libSceTiny.sprx")).expect("removed");
    let out = w.s.0.join("out");
    let (code, _, err) = w.run(InProject {
        out: Some(out.clone()),
        ..InProject::default()
    });
    assert_eq!(1, code, "{err}");
    assert!(err.contains("ps4: no reach.json made"), "{err}");
    assert!(written(&err).iter().all(|f| !f.contains("reach.json")));
    assert!(!out.join(rel).exists());
}
