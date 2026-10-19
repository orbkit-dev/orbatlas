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

/// Where the image no library is measured from lies in the firmware, and its file name.
const PRIVATE_LIB: &str = "system/priv/lib";
const CALLS_IMAGE: &str = "libSceKernelCalls.sprx";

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
        World::with(name, false)
    }

    /// With `identity`, the identity images (atlas-testkit's identity_a and identity_b, which share
    /// code) below another directory of the firmware too, which no library is measured from.
    fn with(name: &str, identity: bool) -> World {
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
    assert!(!err.contains("inputs:"), "a library measured: {err}");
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
