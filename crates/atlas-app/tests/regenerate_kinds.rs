// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-26 over synthetic modules: `measure --all` makes again only the files whose recorded
//! digest is not this orbatlas's of their kind, and keeps every other file byte for byte; with every
//! file current it measures nothing; and `--check` says a stale file stale. Each with its control.
//! The store, the project and the home are the test's own.
//!
//! A change of one kind's code is seen by `measure --all` only as that kind's files recording
//! another digest than the one this build makes the kind at; the test makes that state by writing
//! another digest into the `values` files, as a build with other `values` code would have left them
//! (that an edit of one kind's code moves that kind's digest and no other's is
//! atlas-measure's tests/measuring_sources.rs).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_app::commands::in_project::{in_project, InProject, SYSTEM_LIB};
use atlas_app::commands::{Cache, Io, Locator};
use atlas_format::layout::Family;
use atlas_project::{Project, Store, Tool};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A project over a store of its own (tiny's module and its caller as firmware 11.00's system
/// modules, the caller as the corpus `tinyapps`), libSceTiny measured into it with its corpus.
struct World {
    s: Scratch,
    project: PathBuf,
    store: PathBuf,
}

impl World {
    fn new(name: &str) -> World {
        let dir = std::env::temp_dir().join(format!(
            "atlas-app-regenerate-{name}-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("mkdir");
        let s = Scratch(dir);
        let build = s.0.join("build");
        let tiny = atlas_testkit::sce::build(&build.join("tiny"), &[]).expect("tiny.c builds");
        let caller = atlas_testkit::sce::build_caller(&build.join("caller")).expect("caller");
        let lib = s.0.join("dump").join(SYSTEM_LIB);
        std::fs::create_dir_all(&lib).expect("mkdir");
        std::fs::copy(&tiny, lib.join("libSceTiny.sprx")).expect("copy");
        std::fs::copy(&caller, lib.join("libSceTinyCaller.sprx")).expect("copy");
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

/// A change of one kind's code (its files at another digest) makes `measure --all` write that
/// kind's files and keep every other byte for byte; with every file current it measures nothing.
/// The control: every file at another digest (a change of the code every kind is made from) is
/// written whole.
#[test]
fn measure_all_makes_again_only_the_files_of_the_kind_whose_digest_moved() {
    let w = World::new("one-kind");
    let before = w.files();
    assert!(before.len() >= 8, "{:?}", before.keys());
    // Every file current: nothing is measured, nothing written.
    let (code, out, err) = w.all(false);
    assert_eq!(0, code, "{err}");
    assert!(!err.contains("inputs:"), "measured although current: {err}");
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
/// `measure --all` write the library's kernel.json alone and keep every other file byte for byte;
/// a corpus has no kernel file. The control: a change of the code core is made from (core's files
/// at another digest) writes core.json and leaves kernel.json, which is not made from core's file.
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
    assert_eq!(planted, vec!["ps4/libSceTiny/kernel.json".to_string()]);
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
