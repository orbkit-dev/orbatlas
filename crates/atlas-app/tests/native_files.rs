// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.91 over synthetic modules: a PS5 library that has a native file (`<name>.native.sprx`)
//! is measured from it, and the code of a library that nothing measures is read from it. The store
//! has one library of each kind that a PS5 firmware has: the native file under the plain name
//! (libSceTiny), under a name of its own (libSceTinyOwn) and under a name with a dot
//! (libSceTinyDot); libSceTinyPlain has a plain file only and is the control. The library asked for
//! is always the one measured; where its native file has another name, the answer says that name.

mod support;

use std::path::{Path, PathBuf};

use atlas_api::{Atlas, FunctionId, ListQuery, Refusal};
use atlas_app::api::App;
use atlas_app::commands::in_project::{in_project, InProject, SYSTEM_LIB};
use atlas_app::commands::{Cache, Io, Locator};
use atlas_measure::module_cache;
use atlas_project::{Project, Store, Tool};
use atlas_testkit::sce;

const FIRMWARE: &str = "7.00";
const PLAIN: &str = "libSceTiny";
const OWN: &str = "libSceTinyOwn";
const OWN_NATIVE: &str = "libSceTinyOwn_native";
const DOT: &str = "libSceTinyDot";
const DOT_NATIVE: &str = "libSceTinyDot.native";
const ALONE: &str = "libSceTinyPlain";

struct World {
    dir: atlas_testkit::temp::TempDir,
    project: PathBuf,
    store: PathBuf,
}

impl World {
    /// The store with its native files only where `native`, and a project of PS5 alone.
    fn new(native: bool) -> World {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let lib = dir.join("dump").join(SYSTEM_LIB);
        std::fs::create_dir_all(&lib).expect("mkdir");
        let put = |file: &str, library: &str, flags: &[&str]| {
            let built =
                sce::build_ps5_exporting_as(&dir.join("build").join(file), flags, &[], library)
                    .expect("tiny.c, PS5");
            std::fs::copy(built, lib.join(format!("{file}.sprx"))).expect("copy");
        };
        for library in [PLAIN, OWN, DOT, ALONE] {
            put(library, library, &[]);
        }
        if native {
            // A fourth argument: what is measured says which of the two files it was read from.
            let flags = &["-DTINY_FOURTH_ARG"];
            put("libSceTiny.native", PLAIN, flags);
            put("libSceTinyOwn.native", OWN_NATIVE, flags);
            put("libSceTinyDot.native", DOT_NATIVE, flags);
        }
        let store = dir.join("store");
        Store::init(&store)
            .and_then(|s| {
                let read = &atlas_app::commands::store::read_dump;
                s.add_firmware(&dir.join("dump"), "ps5", FIRMWARE, read)
            })
            .expect("a store");
        let project = dir.join("project");
        std::fs::create_dir_all(&project).expect("mkdir");
        let mut p = Project::create(
            &project,
            Tool {
                commit: "0".repeat(40),
                measuring_digest: atlas_app::commands::project::running().measuring_digest,
            },
        )
        .expect("a project");
        p.file.store.needs = vec![format!("ps5/firmware/{FIRMWARE}")];
        p.save().expect("saved");
        World {
            dir,
            project,
            store,
        }
    }

    fn locator(&self) -> Locator {
        Locator {
            home: Some(self.dir.join("home")),
            store_var: Some(self.store.clone().into_os_string()),
        }
    }

    /// `measure --library <library>`: what it says beside its result.
    fn measure(&self, library: &str) -> String {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = in_project(
            &InProject {
                root: self.project.clone(),
                library: Some(library.into()),
                sweep_cache: Some(self.dir.join("sweep")),
                ..InProject::default()
            },
            &self.locator(),
            Cache::at(&self.dir.join("home")),
            &mut Io {
                out: &mut out,
                err: &mut err,
            },
        );
        let err = String::from_utf8_lossy(&err).into_owned();
        assert_eq!(0, code, "{library}: {err}");
        err
    }

    fn root(&self) -> PathBuf {
        self.project.join("measured/ps5")
    }

    /// The console path of the image `library` was measured from, and fnThreeArgs' arity floor.
    fn read(&self, library: &str) -> (String, u64) {
        let doc = atlas_format::layout::read(&self.root(), library).expect("written");
        assert_eq!(doc["library"], library);
        let floor =
            &doc["functions"][atlas_shared::nid("fnThreeArgs").as_str()]["arity"]["floor"]["value"];
        (
            doc["image"]["source_path"].as_str().expect("path").into(),
            floor.as_u64().expect("a floor"),
        )
    }

    fn open(&self) -> App {
        atlas_app::commands::project::open(
            &self.project,
            None,
            &self.locator(),
            Ok(support::settings()),
        )
        .unwrap_or_else(|e| panic!("{e}"))
        .app
    }
}

/// `check <names> <measured>`: its exit code, and what it says of a file that it cannot read.
fn check(names: &Path, measured: &str) -> (i32, String) {
    let c = atlas_app::commands::check::Check {
        positional: vec![names.display().to_string(), measured.into()],
        no_store: true,
        ..Default::default()
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = atlas_app::commands::check::check(
        &c,
        &support::settings(),
        &mut Io {
            out: &mut out,
            err: &mut err,
        },
    );
    (code, String::from_utf8_lossy(&err).into_owned())
}

fn at(file: &str) -> String {
    format!("/{SYSTEM_LIB}/{file}")
}

#[test]
fn a_library_is_measured_from_its_native_file_under_the_name_that_file_exports() {
    let w = World::new(true);
    let said = w.measure(PLAIN);
    assert_eq!((at("libSceTiny.native.sprx"), 4), w.read(PLAIN));
    assert!(
        said.contains("libSceTiny.sprx also exports libSceTiny"),
        "the plain file is passed over in silence: {said}"
    );
    w.measure(OWN_NATIVE);
    assert_eq!((at("libSceTinyOwn.native.sprx"), 4), w.read(OWN_NATIVE));
    w.measure(DOT_NATIVE);
    assert_eq!((at("libSceTinyDot.native.sprx"), 4), w.read(DOT_NATIVE));

    // The controls: a library with a plain file only is measured from it, and the same names in a
    // store without native files are measured from the plain ones, or not at all.
    let said = w.measure(ALONE);
    assert_eq!((at("libSceTinyPlain.sprx"), 3), w.read(ALONE));
    assert!(!said.contains("native"), "{said}");
    let w = World::new(false);
    w.measure(PLAIN);
    assert_eq!((at("libSceTiny.sprx"), 3), w.read(PLAIN));
}

#[test]
fn the_plain_library_is_measured_as_asked_and_the_native_one_is_named() {
    let w = World::new(true);
    for (library, native, file) in [
        (OWN, OWN_NATIVE, "libSceTinyOwn"),
        (DOT, DOT_NATIVE, "libSceTinyDot"),
    ] {
        let said = w.measure(library);
        assert_eq!((at(&format!("{file}.sprx")), 3), w.read(library));
        assert!(
            said.contains(&format!(
                "{file}.native.sprx is the file that a PS5 program loads, and it exports {native}, \
                 not {library}"
            )),
            "{said}"
        );
        assert!(
            !w.root().join(native).exists(),
            "{native} was not asked for"
        );
    }
    // The control: without the native file nothing is said.
    let said = World::new(false).measure(OWN);
    assert!(!said.contains("native"), "{said}");
}

#[test]
fn the_code_of_a_library_that_nothing_measures_is_read_from_the_same_file() {
    let w = World::new(true);
    let image = |store: &Path, library: &str| {
        module_cache::unmeasured(store, None, "ps5", library, FIRMWARE)
            .map(|m| m["image"]["source_path"].as_str().unwrap_or("").to_string())
    };
    for (library, file) in [
        (PLAIN, "libSceTiny.native.sprx"),
        (OWN, "libSceTinyOwn.sprx"),
        (OWN_NATIVE, "libSceTinyOwn.native.sprx"),
        (DOT, "libSceTinyDot.sprx"),
        (DOT_NATIVE, "libSceTinyDot.native.sprx"),
        (ALONE, "libSceTinyPlain.sprx"),
    ] {
        assert_eq!(Ok(at(file)), image(&w.store, library), "{library}");
    }
    // A native file laid out for PS4 is no PS5 library's. The control is the same library built for
    // PS5 in its place.
    let lib = module_cache::firmware_dir(&w.store, "ps5", FIRMWARE).join(SYSTEM_LIB);
    let native = lib.join("libSceTinyPlain.native.sprx");
    let build = w.dir.join("other-layout");
    let ps4 = sce::build_exporting_as(&build, &[], &[], ALONE).expect("tiny.c, PS4");
    std::fs::copy(ps4, &native).expect("copy");
    assert_eq!(Ok(at("libSceTinyPlain.sprx")), image(&w.store, ALONE));
    let ps5 = sce::build_ps5_exporting_as(&build, &[], &[], ALONE).expect("tiny.c, PS5");
    std::fs::copy(ps5, &native).expect("copy");
    assert_eq!(
        Ok(at("libSceTinyPlain.native.sprx")),
        image(&w.store, ALONE)
    );
    std::fs::remove_file(&native).expect("removed");
    // A native file that does not read is said where it could be the one asked for. The control is
    // a library that is found before it is read.
    std::fs::write(lib.join("libSceBroken.native.sprx"), b"no image").expect("written");
    let why = image(&w.store, OWN_NATIVE).expect_err("refused");
    assert!(why.contains("libSceBroken.native.sprx"), "{why}");
    assert_eq!(Ok(at("libSceTiny.native.sprx")), image(&w.store, PLAIN));
    // The control: a store without native files.
    let w = World::new(false);
    assert_eq!(Ok(at("libSceTiny.sprx")), image(&w.store, PLAIN));
    let why = image(&w.store, OWN_NATIVE).expect_err("refused");
    assert!(why.contains("No libSceTinyOwn_native.sprx"), "{why}");
}

#[test]
fn a_library_opened_by_its_plain_name_says_what_its_native_one_is_called() {
    let w = World::new(true);
    w.measure(OWN_NATIVE);
    let hint = "PS5 programs use the native library instead: libSceTinyOwn_native, measured from \
                /system/common/lib/libSceTinyOwn.native.sprx";
    let refused =
        |a: &App, library: &str| match a.function_list(a.revision(), &ListQuery::of(library)) {
            Err(Refusal::NotFound { why }) => why,
            other => panic!("{other:?}"),
        };
    // Asked first, and with another library open.
    let a = w.open();
    let said = format!("no library {OWN} is measured. {hint}");
    assert_eq!(said, refused(&a, OWN));
    a.function_list(a.revision(), &ListQuery::of(OWN_NATIVE))
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(said, refused(&a, OWN));
    // Its code is still shown, read only, from the plain file; the banner says the other name.
    let f = |library: &str| FunctionId::base(library, atlas_shared::nid("fnThreeArgs"));
    let banner = |library: &str| {
        a.function_c(a.revision(), &f(library))
            .unwrap_or_else(|r| panic!("{r}"))
            .banner
            .expect("read only")
    };
    assert!(banner(OWN).ends_with(hint), "{}", banner(OWN));
    // check says it where the measured directory of the old name is gone, and a library opened by
    // itself does.
    let names = w.project.join("names.yaml");
    let schema = atlas_choices::names::SCHEMA;
    let checked = |library: &str| {
        let text = format!("schema: \"{schema}\"\nlibrary: \"{library}\"\n");
        std::fs::write(&names, text).expect("written");
        let measured = w.root().join(library).display().to_string();
        let (code, err) = check(&names, &measured);
        assert_eq!(1, code, "{err}");
        err
    };
    assert!(checked(OWN).trim_end().ends_with(hint), "{}", checked(OWN));
    let mut inputs =
        atlas_app::launch::Inputs::new(&w.project, w.store.clone(), support::settings());
    inputs.platform = Some("ps5".into());
    let alone = |library: &str| match atlas_app::launch::open_library(library, &inputs) {
        Err(why) => why,
        Ok(_) => panic!("{library} opened"),
    };
    assert_eq!(said, alone(OWN));
    // The controls: a library without a native file, opened, checked and shown, and a name that
    // the measured library's begins with, which no native file has.
    for other in [ALONE, "libSceTinyOw"] {
        for said in [refused(&a, other), checked(other), alone(other)] {
            assert!(!said.contains("native"), "{said}");
        }
    }
    assert!(!banner(ALONE).contains("native"), "{}", banner(ALONE));
}
