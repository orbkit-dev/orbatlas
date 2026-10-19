// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-11 over synthetic modules: `measure --library` in a project finds a library's inputs in the
//! store (docs/measure.md) and writes the file the per-image form writes with them, byte for byte;
//! a library, a firmware or a pin the project and the store do not hold is refused, naming it; and
//! `measure --all` regenerates measured/ (`--check` comparing, writing nothing). Each with its
//! control. The store, the project and the home are the test's own.

use std::path::{Path, PathBuf};

use atlas_app::commands::in_project::{callers_name, in_project, Context, InProject, SYSTEM_LIB};
use atlas_app::commands::measure::{measure, Measure};
use atlas_app::commands::{Cache, Io, Locator};
use atlas_project::{Project, Store, Tool};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "atlas-app-measure-project-{name}-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("mkdir");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A project over a store of its own: firmware 11.00's system/common/lib holds tiny's module as
/// libSceTiny.sprx, the same image as libSceTiny_sys.sprx, libSceTinyForNeoMode.sprx and
/// libSceTiny_web.sprx, its caller, and tiny's module built as libkernel; the corpus `tinyapps` holds
/// the caller.
struct World {
    s: Scratch,
    project: PathBuf,
    store: PathBuf,
}

impl World {
    fn new(name: &str) -> World {
        let s = Scratch::new(name);
        let build = s.0.join("build");
        let tiny = atlas_testkit::sce::build(&build.join("tiny"), &[]).expect("tiny.c builds");
        let caller = atlas_testkit::sce::build_caller(&build.join("caller")).expect("caller");
        let kernel =
            atlas_testkit::sce::build_exporting_as(&build.join("k"), &[], &[], "libkernel")
                .expect("tiny.c builds as libkernel");
        let dump = s.0.join("dump");
        let lib = dump.join(SYSTEM_LIB);
        std::fs::create_dir_all(&lib).expect("mkdir");
        for name in [
            "libSceTiny.sprx",
            "libSceTiny_sys.sprx",
            "libSceTinyForNeoMode.sprx",
            "libSceTiny_web.sprx",
        ] {
            std::fs::copy(&tiny, lib.join(name)).expect("copy");
        }
        std::fs::copy(&caller, lib.join("libSceTinyCaller.sprx")).expect("copy");
        std::fs::copy(&kernel, lib.join("libkernel.sprx")).expect("copy");
        let apps = s.0.join("apps/APP0001");
        std::fs::create_dir_all(&apps).expect("mkdir");
        std::fs::copy(&caller, apps.join("app.sprx")).expect("copy");

        let store = s.0.join("store");
        let st = Store::init(&store).expect("a store");
        st.add_firmware(
            &dump,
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
        World { s, project, store }
    }

    fn lib(&self) -> PathBuf {
        self.store.join("ps4/firmware/11.00").join(SYSTEM_LIB)
    }

    fn locator(&self) -> Locator {
        Locator {
            home: Some(self.s.0.join("home")),
            store_var: Some(self.store.clone().into_os_string()),
        }
    }

    fn cache(&self) -> Cache {
        Cache::at(&self.s.0.join("home"))
    }

    fn sweep(&self) -> PathBuf {
        self.s.0.join("sweep")
    }

    /// `measure` in the project as `m` asks: its exit code, its output and its diagnostics.
    fn run(&self, m: InProject) -> (i32, String, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = in_project(
            &InProject {
                root: self.project.clone(),
                sweep_cache: Some(self.sweep()),
                ..m
            },
            &self.locator(),
            self.cache(),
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

    fn library(&self, library: &str) -> InProject {
        InProject {
            library: Some(library.into()),
            ..InProject::default()
        }
    }

    fn measured(&self, rel: &str) -> PathBuf {
        self.project.join("measured").join(rel)
    }
}

/// The per-image form's file for `m`, to stdout.
fn per_image(m: Measure) -> String {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = measure(
        &Measure { stdout: true, ..m },
        &mut Io {
            out: &mut out,
            err: &mut err,
        },
    );
    assert_eq!(0, code, "{}", String::from_utf8_lossy(&err));
    String::from_utf8(out).expect("UTF-8")
}

#[test]
fn measure_library_writes_what_the_per_image_form_writes_with_the_inputs_it_found() {
    let w = World::new("library");
    let (code, _, err) = w.run(w.library("libSceTiny"));
    assert_eq!(0, code, "{err}");
    // The document its files assemble into is what the per-image form writes to stdout.
    let ours = atlas_format::render::render(
        &atlas_format::layout::read_library(&w.measured("ps4/libSceTiny")).expect("written"),
    );
    // The image named after the library, its _sys image as a system image, its ForNeoMode image as
    // a variant, the system modules as callers; libSceTiny_web.sprx named and not measured.
    assert!(
        err.contains("libSceTiny_web.sprx also exports libSceTiny") && err.contains("not measured"),
        "{err}"
    );
    let lib = w.lib();
    let given = Measure {
        image: lib.join("libSceTiny.sprx"),
        library: "libSceTiny".into(),
        callers: Some(lib.clone()),
        callers_name: Some(callers_name("ps4", "11.00")),
        other_images: vec![lib.join("libSceTinyForNeoMode.sprx")],
        system_images: vec![lib.join("libSceTiny_sys.sprx")],
        sweep_cache: Some(w.sweep()),
        ..Measure::default()
    };
    assert_eq!(per_image(given.clone()), ours);
    assert!(ours.contains("\"role\": \"system\"") && ours.contains("\"role\": \"variant\""));
    assert!(ours.contains("system modules, /system/common/lib, firmware 11.00"));
    // The controls: without the system image, or without the callers, the per-image form gives
    // another file, so the comparison above sees which inputs were found.
    let no_system = per_image(Measure {
        system_images: vec![],
        ..given.clone()
    });
    assert_ne!(no_system, ours);
    let no_callers = per_image(Measure {
        callers: None,
        callers_name: None,
        ..given
    });
    assert_ne!(no_callers, ours);

    // --check: current, then a planted byte is a difference and nothing is written.
    let check = InProject {
        check: true,
        ..w.library("libSceTiny")
    };
    let (code, out, err) = w.run(check.clone());
    assert_eq!(0, code, "{err}");
    assert!(out.contains("current"), "{out}");
    let core = w.measured("ps4/libSceTiny/core.json");
    let text = std::fs::read_to_string(&core).expect("read");
    let planted = text.replacen("\"functions\"", "\"function\"", 1);
    assert_ne!(planted, text);
    std::fs::write(&core, &planted).expect("planted");
    let (code, _, err) = w.run(check);
    assert_eq!(1, code);
    assert!(
        err.contains("not what its inputs give now: core.json"),
        "{err}"
    );
    assert_eq!(planted, std::fs::read_to_string(&core).expect("read"));
}

#[test]
fn what_the_project_or_the_store_does_not_hold_is_refused_naming_it() {
    let w = World::new("refused");
    let (code, _, err) = w.run(w.library("libSceNope"));
    assert_eq!(1, code);
    assert!(
        err.contains(
            "libSceNope: no image of the store's ps4/firmware/11.00/system/common/lib exports it"
        ),
        "{err}"
    );
    assert!(!w.measured("ps4/libSceNope").exists());

    let at = |fw: &str| InProject {
        firmware: Some(fw.into()),
        ..w.library("libSceTiny")
    };
    let (code, _, err) = w.run(at("9.00"));
    assert_eq!(1, code);
    assert!(
        err.contains("store.needs has no ps4/firmware/9.00"),
        "{err}"
    );
    let mut p = Project::open(&w.project).expect("opens");
    p.file.store.needs.push("ps4/firmware/9.00".into());
    p.save().expect("saved");
    let (code, _, err) = w.run(at("9.00"));
    assert_eq!(1, code);
    assert!(
        err.contains("holds no ps4/firmware/9.00/system/common/lib"),
        "{err}"
    );

    // libkernel's module is measured with FreeBSD's table, which the project must pin.
    let (code, _, err) = w.run(w.library("libkernel"));
    assert_eq!(1, code);
    assert!(err.contains("pins no freebsd-11"), "{err}");
    let mut p = Project::open(&w.project).expect("opens");
    p.file.pins.insert(
        "freebsd-11".into(),
        atlas_project::Pin {
            source: "https://github.com/freebsd/freebsd-src".into(),
            commit: Some("5ed7eb0d97ba4436218e810f61bd059acba984c2".into()),
            ..atlas_project::Pin::default()
        },
    );
    p.save().expect("saved");
    // Pinned, the tree is looked for where `cargo xtask bootstrap` puts it: not in this test's
    // home, so refused naming it; in the machine's, found.
    let (code, _, err) = w.run(w.library("libkernel"));
    assert_eq!(1, code);
    assert!(
        err.contains("ps4-abi-freebsd-5ed7eb0d97ba/sys/kern/syscalls.master"),
        "{err}"
    );
    let mut ctx = Context::open(
        &w.project,
        &w.locator(),
        Cache::from_env().expect("HOME"),
        None,
    )
    .expect("opens");
    let found = ctx
        .find("ps4", "libkernel", "11.00")
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        Some("5ed7eb0d97ba"),
        found.measure.kernel_arity_commit.as_deref()
    );
    let master = found.measure.kernel_arity_from.expect("the table");
    assert!(master.is_file(), "{}", master.display());

    // The control: the library the store holds is measured.
    let (code, _, err) = w.run(w.library("libSceTiny"));
    assert_eq!(0, code, "{err}");
}

/// ATL-66.1: an image of the store's system modules that does not read is refused, naming it and
/// why, never left out. The control is the same store without it, which measures.
#[test]
fn an_image_that_does_not_read_is_reported_never_dropped() {
    let w = World::new("unread");
    let broken = w.lib().join("libSceBroken.sprx");
    std::fs::write(&broken, b"not an image").expect("written");
    let (code, _, err) = w.run(w.library("libSceTiny"));
    assert_eq!(1, code);
    assert!(
        err.contains(&format!("{}: neither an ELF nor a SELF", broken.display())),
        "{err}"
    );
    let mut ctx = Context::open(&w.project, &w.locator(), w.cache(), None).expect("opens");
    let why = ctx.libraries("11.00").expect_err("refused");
    assert!(
        why.contains("1 of the store's images of firmware 11.00 do not read"),
        "{why}"
    );

    std::fs::remove_file(&broken).expect("removed");
    let (code, _, err) = w.run(w.library("libSceTiny"));
    assert_eq!(0, code, "{err}");
}

/// Every file below `dir`, relative, with its bytes.
/// The images of the store no library is measured from given their kernel.json, and every
/// platform's identity files made (decision-31), by `measure --all` into measured/ (ATL-88 stage
/// 2), and how many files that is.
fn settle_images(w: &World) -> usize {
    let measured = w.project.join("measured");
    let (code, _, err) = w.run(InProject {
        out: Some(measured.clone()),
        ..InProject::default()
    });
    assert_eq!(0, code, "{err}");
    let identity: usize = ["ps4", "ps5"]
        .iter()
        .map(|p| atlas_format::identity::every(&measured.join(p)).len())
        .sum();
    atlas_format::image_kernel::every(&measured).len() + identity
}

fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).expect("a directory").flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p.strip_prefix(dir).expect("below").display().to_string();
                out.push((rel, std::fs::read(&p).expect("read")));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn measure_all_regenerates_measured_and_check_writes_nothing() {
    let w = World::new("all");
    let (code, _, err) = w.run(w.library("libSceTiny"));
    assert_eq!(0, code, "{err}");
    // A caller corpus's file, as ps4-abi's ingest-callers wrote one.
    let callee = atlas_format::layout::read_library(&w.measured("ps4/libSceTiny")).expect("read");
    let corpus = atlas_measure::ceilings::Corpus::scan(
        &w.store.join("ps4/callers/tinyapps"),
        "tiny's applications",
    )
    .expect("scans");
    let doc = atlas_measure::corpus::ingest(
        &callee,
        &atlas_measure::corpus::Request {
            id: "tinyapps",
            corpus: &corpus,
            budget: Some(100_000),
        },
    )
    .expect("ingests");
    let callers = w.measured("ps4/callers/tinyapps/libSceTiny");
    atlas_app::tiny::write_measured(&callers, &doc, atlas_format::layout::Family::Corpus)
        .expect("written");
    let corpus_files = tree(&callers);
    // The images no library is measured from, given their kernel.json (ATL-88 stage 2).
    let images = settle_images(&w);
    let files = atlas_format::layout::LIBRARY_KINDS.len()
        + atlas_format::layout::CORPUS_KINDS.len()
        + images;
    let corpus_core = callers.join("core.json");
    let corpus_text = std::fs::read_to_string(&corpus_core).expect("read");
    std::fs::write(w.measured("README.md"), "a person's\n").expect("write");

    let all = |check: bool, out: Option<PathBuf>| InProject {
        check,
        out,
        ..InProject::default()
    };
    let (code, out, err) = w.run(all(true, None));
    assert_eq!(0, code, "{err}");
    assert!(
        out.contains(&format!("{files} file(s), each what its inputs give now")),
        "{out}"
    );

    // The controls: a byte changed and a file nothing gives are reported, and nothing is written.
    let planted = corpus_text.replacen("\"functions\"", "\"function\"", 1);
    std::fs::write(&corpus_core, &planted).expect("planted");
    std::fs::create_dir_all(w.measured("ps4/hardware")).expect("mkdir");
    std::fs::write(w.measured("ps4/hardware/stale.json"), "{}").expect("planted");
    let before = tree(&w.project.join("measured"));
    let (code, _, err) = w.run(all(true, None));
    assert_eq!(1, code);
    assert!(
        err.contains("callers/tinyapps/libSceTiny/core.json: not what its inputs give now"),
        "{err}"
    );
    assert!(
        err.contains("hardware/stale.json: nothing measure --all regenerates gives this file"),
        "{err}"
    );
    assert!(err.contains("2 difference(s)"), "{err}");
    assert_eq!(before, tree(&w.project.join("measured")));

    // Into measured/ it is the desktop's Regenerate (ATL-9.3): a run with a file nothing gives
    // fails and leaves measured/ and orbatlas.toml as they were, the stale file reported and kept.
    let digest = |w: &World| {
        Project::open(&w.project)
            .expect("opens")
            .file
            .orbatlas
            .measuring_digest
    };
    let mut p = Project::open(&w.project).expect("opens");
    p.file.orbatlas.measuring_digest = "0".repeat(64);
    p.save().expect("saved");
    let (code, _, err) = w.run(all(false, None));
    assert_eq!(1, code, "{err}");
    assert_eq!(before, tree(&w.project.join("measured")));
    assert_eq!(
        "0".repeat(64),
        digest(&w),
        "the control: no digest recorded"
    );
    assert!(w.measured("ps4/hardware/stale.json").is_file());
    std::fs::remove_file(w.measured("ps4/hardware/stale.json")).expect("removed");
    // Without it, measured/ is swapped for what the run made and the digest recorded; a file at
    // this orbatlas's digest of its kind is kept as it is (decision-26), the planted byte with it.
    let (code, out, err) = w.run(all(false, None));
    assert_eq!(0, code, "{err}");
    assert!(
        out.contains(&format!("measured/ regenerated: {files} file(s)")),
        "{out}"
    );
    assert_eq!(
        planted,
        std::fs::read_to_string(&corpus_core).expect("read")
    );
    // The control: the file made stale (another digest), it is made again, and only it.
    let stale = planted.replace(
        &atlas_measure::ingest::kind_digest(atlas_format::layout::Family::Corpus, "core"),
        &"f".repeat(64),
    );
    assert_ne!(stale, planted);
    std::fs::write(&corpus_core, &stale).expect("made stale");
    let before = tree(&w.project.join("measured"));
    let (code, out, err) = w.run(all(false, None));
    assert_eq!(0, code, "{err}");
    assert!(
        out.contains(&format!("measured/ regenerated: {files} file(s)")),
        "{out}"
    );
    assert_eq!(corpus_files, tree(&callers));
    let after = tree(&w.project.join("measured"));
    let changed: Vec<&String> = after
        .iter()
        .filter(|(rel, bytes)| before.iter().find(|(r, _)| r == rel).map(|(_, b)| b) != Some(bytes))
        .map(|(rel, _)| rel)
        .collect();
    assert_eq!(changed, vec!["ps4/callers/tinyapps/libSceTiny/core.json"]);
    assert_eq!(
        "a person's\n",
        std::fs::read_to_string(w.measured("README.md")).expect("kept")
    );
    assert_eq!(atlas_measure::ingest::MEASURING_DIGEST, digest(&w));
    assert!(
        !std::fs::read_dir(&w.project)
            .expect("the project")
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with(".orbatlas-job")),
        "the staging is removed"
    );
    let (code, _, err) = w.run(all(true, None));
    assert_eq!(0, code, "{err}");

    // --out: the same files into another directory, the project's untouched.
    let elsewhere = w.s.0.join("elsewhere");
    let before = tree(&w.project.join("measured"));
    let (code, out, err) = w.run(all(false, Some(elsewhere.clone())));
    assert_eq!(0, code, "{err}");
    assert!(
        out.contains(&format!("0 file(s) written, {files} kept as they were")),
        "{out}"
    );
    let mut want = before.clone();
    want.retain(|(rel, _)| rel != "README.md");
    assert_eq!(want, tree(&elsewhere));
    assert_eq!(before, tree(&w.project.join("measured")));
}

/// A project over PS4 11.00 (World's) and PS5 7.00: the PS5 group's system/common/lib holds tiny's
/// module built as a PS5 one as libSceTiny.sprx, its PS5 caller, and tiny's PS4 module as
/// store.prx, an image of the other platform among them as the 7.00 dump carries one.
fn with_ps5(name: &str, needs_ps4: bool) -> World {
    let w = World::new(name);
    let build = w.s.0.join("build5");
    let tiny = atlas_testkit::sce::build_ps5(&build.join("tiny"), &[]).expect("tiny.c, PS5");
    let caller = atlas_testkit::sce::build_caller_ps5(&build.join("caller")).expect("caller, PS5");
    let dump = w.s.0.join("dump5");
    let lib = dump.join(SYSTEM_LIB);
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::copy(&tiny, lib.join("libSceTiny.sprx")).expect("copy");
    std::fs::copy(&tiny, lib.join("libSceTinyCopy.sprx")).expect("copy");
    std::fs::copy(&caller, lib.join("libSceTinyCaller.sprx")).expect("copy");
    std::fs::copy(w.lib().join("libSceTiny.sprx"), lib.join("store.prx")).expect("copy");
    Store::open(&w.store)
        .expect("the store")
        .add_firmware(&dump, "ps5", "7.00", &atlas_app::commands::store::read_dump)
        .expect("added");
    let mut p = Project::open(&w.project).expect("opens");
    p.file.store.needs = if needs_ps4 {
        vec![
            "ps4/firmware/11.00".into(),
            "ps4/callers/tinyapps".into(),
            "ps5/firmware/7.00".into(),
        ]
    } else {
        vec!["ps5/firmware/7.00".into()]
    };
    p.save().expect("saved");
    w
}

/// ATL-66.3: `measure --library --platform ps5` measures the PS5 store's image with PS5's loader
/// into measured/ps5/<lib>/, `image.platform` "ps5" at its firmware 7.00, with the PS5 system
/// modules as its callers and the PS4 image among them named, not measured; PS4's file is the same
/// bytes before and after. `measure --all --check` covers both platforms. The controls: PS4's file
/// names no platform; without ps5/firmware/7.00 in store.needs, `--platform ps5` is refused and
/// `--all` reports the PS5 file as nothing it regenerates; `--all --platform` is a usage error.
#[test]
fn measure_platform_ps5_writes_measured_ps5_and_leaves_ps4_s_file_as_it_was() {
    let w = with_ps5("ps5", true);
    let (code, _, err) = w.run(w.library("libSceTiny"));
    assert_eq!(0, code, "{err}");
    let ps4 = tree(&w.measured("ps4/libSceTiny"));
    let five = InProject {
        platform: Some("ps5".into()),
        ..w.library("libSceTiny")
    };
    let (code, _, err) = w.run(five.clone());
    assert_eq!(0, code, "{err}");
    assert!(
        err.contains("store.prx also exports libSceTiny, laid out for ps4; not measured as ps5's"),
        "{err}"
    );
    assert!(err.contains("--platform ps5"), "{err}");
    let doc = atlas_format::layout::read_library(&w.measured("ps5/libSceTiny")).expect("PS5's");
    assert_eq!(doc["image"]["platform"], "ps5");
    assert_eq!(doc["image"]["firmware"], "7.00");
    assert_eq!(
        doc["image"]["source_path"],
        "/system/common/lib/libSceTiny.sprx"
    );
    let pins = doc["pins"].to_string();
    assert!(
        pins.contains("system modules, /system/common/lib, PS5 firmware 7.00"),
        "{pins}"
    );
    assert!(atlas_format::validate::check_value(&doc, true).is_empty());
    assert_eq!(ps4, tree(&w.measured("ps4/libSceTiny")));
    let four = atlas_format::layout::read_library(&w.measured("ps4/libSceTiny")).expect("PS4's");
    assert!(four["image"].get("platform").is_none());

    let images = settle_images(&w);
    let all = InProject {
        check: true,
        ..InProject::default()
    };
    let (code, out, err) = w.run(all.clone());
    assert_eq!(0, code, "{err}");
    assert!(
        out.contains(&format!(
            "{} file(s), each what its inputs give now",
            2 * atlas_format::layout::LIBRARY_KINDS.len() + images
        )),
        "{out}"
    );
    let (code, _, err) = w.run(InProject {
        platform: Some("ps5".into()),
        ..all.clone()
    });
    assert_eq!(2, code, "{err}");

    // The controls: the project no longer needs PS5's firmware.
    let mut p = Project::open(&w.project).expect("opens");
    p.file.store.needs.retain(|g| !g.starts_with("ps5/"));
    p.save().expect("saved");
    let (code, _, err) = w.run(five);
    assert_eq!(1, code);
    assert!(
        err.contains("store.needs names no ps5/firmware/<fw>"),
        "{err}"
    );
    let (code, _, err) = w.run(all);
    assert_eq!(1, code);
    assert!(
        err.contains("ps5/libSceTiny/core.json: nothing measure --all regenerates gives this file"),
        "{err}"
    );
}

/// ATL-66.3: a project that needs only PS5's firmware measures PS5 without `--platform`. The
/// control is World's PS4 project, which measures into measured/ps4/<lib>/.
#[test]
fn a_project_of_ps5_alone_measures_ps5_unless_told() {
    let w = with_ps5("ps5-alone", false);
    let (code, _, err) = w.run(w.library("libSceTiny"));
    assert_eq!(0, code, "{err}");
    assert!(atlas_format::layout::is_measured(
        &w.measured("ps5/libSceTiny")
    ));
    assert!(!w.measured("ps4/libSceTiny").exists());
}
