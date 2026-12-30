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

use atlas_api::{
    Atlas, CallAt, CallSite, CorpusImage, Edit, Fact, Followed, FunctionId, ListQuery, Refusal,
    SiteSource, StepAt, SubmitFunction, SystemImage, View, Where,
};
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
/// Two callers of libSceTiny, each in a plain and in a native file: the native file exports the
/// plain name (as libSceAvPlayer's does), or one that its file name does not say (as
/// libSceVideoRecording's does).
const CALLER: &str = "libSceTinyCaller";
const RENAMED: &str = "libSceTinyRenamed";
const RENAMED_NATIVE: &str = "libSceTinyOtherName";
/// An export of tiny.c that the callers and another function of tiny.c call.
const CALLED: &str = "sceTinyTakesPath";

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
            // With the table that says where each function starts, as a console's module has.
            let flags = [
                &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
                flags,
            ]
            .concat();
            let built =
                sce::build_ps5_exporting_as(&dir.join("build").join(file), &flags, &[], library)
                    .expect("tiny.c, PS5");
            std::fs::copy(built, lib.join(format!("{file}.sprx"))).expect("copy");
        };
        for library in [PLAIN, OWN, DOT, ALONE] {
            put(library, library, &[]);
        }
        let put_caller = |file: &str, library: &str, flags: &[&str]| {
            let built = sce::build_caller_ps5_as(&dir.join("build").join(file), flags, library)
                .expect("tiny_caller.c, PS5");
            std::fs::copy(built, lib.join(format!("{file}.sprx"))).expect("copy");
        };
        for library in [CALLER, RENAMED] {
            put_caller(library, library, &[]);
        }
        if native {
            // Every function starts at another address than in the plain file.
            let flags = &["-falign-functions=256"];
            put_caller("libSceTinyCaller.native", CALLER, flags);
            put_caller("libSceTinyRenamed.native", RENAMED_NATIVE, flags);
            // A fourth argument: what is measured says which of the two files it was read from.
            let flags = &["-DTINY_FOURTH_ARG", "-falign-functions=256"];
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

/// Every call site of `name` of libSceTiny in the libraries' images, by the file that it lies in.
fn sites(a: &App, name: &str) -> Vec<(SiteSource, CallSite)> {
    let f = FunctionId::base(PLAIN, atlas_shared::nid(name));
    a.call_sites(a.revision(), &f)
        .unwrap_or_else(|r| panic!("{r}"))
        .groups
        .into_iter()
        .flat_map(|g| {
            let source = g.source.clone();
            g.sites.into_iter().map(move |s| (source.clone(), s))
        })
        .collect()
}

/// The image that the code of `f` is read from, and whether the instruction at `at` is in it.
fn read_at(a: &App, f: &FunctionId, at: u64) -> (Option<String>, bool) {
    let listing = a
        .listing(a.revision(), f)
        .unwrap_or_else(|r| panic!("{f:?}: {r}"));
    let there = listing.lines.iter().any(|l| l.address == Some(at));
    (listing.image, there)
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

#[test]
fn a_library_with_a_dot_in_its_name_is_opened_checked_and_generated() {
    let w = World::new(true);
    w.measure(DOT_NATIVE);
    w.measure(DOT);
    let a = w.open();
    let functions = |library: &str| {
        a.function_list(a.revision(), &ListQuery::of(library))
            .unwrap_or_else(|r| panic!("{library}: {r}"))
            .groups
            .iter()
            .map(|g| g.rows.len())
            .sum::<usize>()
    };
    assert_eq!(functions(DOT_NATIVE), functions(DOT));
    // A session opened on it alone reads its own measurement, not the one of the name before the
    // dot: the function has four arguments there. The control is that other library.
    let floor = |library: &str| {
        let names = w.project.join(format!("names/ps5/{library}.yaml"));
        let session = atlas_app::Session::open(
            atlas_app::NamesPath::new(names).expect("a names path"),
            &w.root().join(library),
        )
        .unwrap_or_else(|e| panic!("{library}: {e}"));
        assert_eq!(session.library(), library);
        let nid = atlas_shared::nid("fnThreeArgs");
        session.measured()["functions"][&nid]["arity"]["floor"]["value"].as_u64()
    };
    assert_eq!((Some(4), Some(3)), (floor(DOT_NATIVE), floor(DOT)));

    // check reads what lies beside the measurement under the whole name: a console's file that does
    // not read stops it. The control is such a file of the name before the dot.
    let names = w.dir.join("names.yaml");
    let schema = atlas_choices::names::SCHEMA;
    std::fs::write(
        &names,
        format!("schema: \"{schema}\"\nlibrary: \"{DOT_NATIVE}\"\n"),
    )
    .expect("written");
    let hardware = w.root().join("hardware");
    std::fs::create_dir_all(&hardware).expect("mkdir");
    let with = |beside: &str| {
        let file = hardware.join(format!("{beside}.json"));
        std::fs::write(&file, "not a measurement").expect("written");
        let said = check(&names, &w.root().join(DOT_NATIVE).display().to_string());
        std::fs::remove_file(&file).expect("removed");
        said
    };
    let (code, err) = with(DOT);
    assert_eq!(0, code, "{err}");
    let (code, err) = with(DOT_NATIVE);
    assert_eq!(1, code, "{err}");
    assert!(err.contains("hardware/libSceTinyDot.native.json"), "{err}");
}

#[test]
fn a_call_site_opens_the_file_that_it_lies_in() {
    let w = World::new(true);
    w.measure(PLAIN);
    let a = w.open();
    let found = sites(&a, CALLED);
    let of = |file: &str| -> Vec<&CallSite> {
        let sites: Vec<_> = found.iter().map(|(_, s)| s).collect();
        let sites: Vec<_> = sites.into_iter().filter(|s| s.image == file).collect();
        assert!(!sites.is_empty(), "no site in {file}");
        sites
    };
    // Nothing measures the two callers. Their code opens by a library's name where that name means
    // the site's file, and by the file where it means the other one.
    let image = |file: &str| SystemImage { path: at(file) }.library();
    for (file, library) in [
        ("libSceTinyCaller.sprx", image("libSceTinyCaller.sprx")),
        ("libSceTinyCaller.native.sprx", CALLER.to_string()),
        ("libSceTinyRenamed.sprx", RENAMED.to_string()),
        ("libSceTinyRenamed.native.sprx", RENAMED_NATIVE.to_string()),
    ] {
        for s in of(file) {
            let f = s.opens.as_ref().expect("in a function");
            assert_eq!(library, f.library, "{file}");
            assert_eq!(
                (Some(file.to_string()), true),
                read_at(&a, f, s.at),
                "{s:?}"
            );
        }
    }
    // The control: the same functions by the library's name are the other file's, and there the
    // instruction is not in each of them.
    let by_name = |s: &&CallSite| {
        let f = s.opens.as_ref().expect("in a function");
        let f = FunctionId::base(CALLER, f.function.clone());
        a.listing(a.revision(), &f).is_ok_and(|l| {
            assert_eq!(Some("libSceTinyCaller.native.sprx"), l.image.as_deref());
            l.lines.iter().any(|l| l.address == Some(s.at))
        })
    };
    assert!(!of("libSceTinyCaller.sprx").iter().all(by_name));

    // The code of the plain file says what it is, and a call to a function of its own leads to the
    // same file.
    let mut followed = 0;
    for s in of("libSceTinyCaller.sprx") {
        let c = a
            .function_c(a.revision(), s.opens.as_ref().expect("in a function"))
            .unwrap_or_else(|r| panic!("{r}"));
        let banner = c.banner.expect("read only");
        assert!(
            banner.starts_with("The code of the file libSceTinyCaller.sprx, "),
            "{banner}"
        );
        let calls = c.lines.iter().flat_map(|l| &l.calls);
        for to in calls.filter_map(|c| c.target.as_ref()) {
            if to.function.starts_with("fn_") {
                let l = a
                    .listing(a.revision(), to)
                    .unwrap_or_else(|r| panic!("{r}"));
                assert_eq!(Some("libSceTinyCaller.sprx"), l.image.as_deref(), "{to:?}");
                followed += 1;
            }
        }
    }
    assert!(followed > 0, "no call to a function of its own");
}

#[test]
fn a_site_in_the_plain_file_of_a_measured_library_opens_the_plain_file() {
    let w = World::new(true);
    w.measure(PLAIN);
    w.measure(CALLER);
    w.measure(RENAMED_NATIVE);
    let a = w.open();
    let found = sites(&a, CALLED);
    let mut seen = std::collections::BTreeSet::new();
    for (source, s) in &found {
        if source == &SiteSource::Own || s.image == "libSceTiny.sprx" {
            continue;
        }
        let (library, measured) = s.library.clone().expect("a system image");
        let f = s.opens.as_ref().expect("in a function");
        assert_eq!((Some(s.image.clone()), true), read_at(&a, f, s.at), "{s:?}");
        let native = [
            "libSceTinyCaller.native.sprx",
            "libSceTinyRenamed.native.sprx",
        ]
        .contains(&s.image.as_str());
        assert_eq!(native, measured, "{s:?}");
        if native {
            assert_eq!(library, f.library);
            // An export of the measured library is its NID, where the plain file has a start only.
            assert!(!f.function.starts_with("fn_"), "{f:?}");
        }
        seen.insert((s.image.clone(), library, f.library.clone()));
    }
    let row = |file: &str, library: &str, opens: String| (file.into(), library.into(), opens);
    let plain = |file: &str| SystemImage { path: at(file) }.library();
    assert_eq!(
        std::collections::BTreeSet::from([
            row("libSceTinyCaller.native.sprx", CALLER, CALLER.into()),
            row(
                "libSceTinyCaller.sprx",
                CALLER,
                plain("libSceTinyCaller.sprx")
            ),
            // By what the native file exports: its name says nothing of the library's.
            row(
                "libSceTinyRenamed.native.sprx",
                RENAMED_NATIVE,
                RENAMED_NATIVE.into()
            ),
            row("libSceTinyRenamed.sprx", RENAMED, RENAMED.into()),
        ]),
        seen
    );
}

#[test]
fn a_library_s_own_call_in_its_other_file_is_not_in_the_measured_image() {
    let w = World::new(true);
    w.measure(PLAIN);
    let a = w.open();
    let found = sites(&a, CALLED);
    let plain: Vec<_> = found
        .iter()
        .filter(|(_, s)| s.image == "libSceTiny.sprx")
        .collect();
    let native: Vec<_> = found
        .iter()
        .filter(|(_, s)| s.image == "libSceTiny.native.sprx")
        .collect();
    assert!(!plain.is_empty() && !native.is_empty(), "{found:?}");
    for (source, s) in &plain {
        assert_eq!(&SiteSource::Libraries, source);
        assert_eq!(Some((PLAIN.to_string(), false)), s.library);
        let f = s.opens.as_ref().expect("in a function");
        assert_eq!(
            SystemImage {
                path: at("libSceTiny.sprx")
            }
            .library(),
            f.library
        );
        assert_eq!((Some(s.image.clone()), true), read_at(&a, f, s.at));
    }
    // The control: the measured file's own calls.
    for (source, s) in &native {
        assert_eq!(&SiteSource::Own, source);
        assert_eq!(Some((PLAIN.to_string(), true)), s.library);
        let f = s.opens.as_ref().expect("in a function");
        assert_eq!(PLAIN, f.library);
        assert_eq!((Some(s.image.clone()), true), read_at(&a, f, s.at));
    }
}

#[test]
fn the_evidence_of_a_step_opens_a_site_of_the_measured_file_only() {
    let w = World::new(true);
    w.measure(PLAIN);
    let a = w.open();
    let function = FunctionId::base(PLAIN, atlas_shared::nid(CALLED));
    let steps = a
        .steps(a.revision(), &function)
        .unwrap_or_else(|r| panic!("{r}"));
    let step = steps.steps.iter().position(|s| s.kind == "arity");
    let step = StepAt {
        function,
        step: step.expect("the arity step"),
    };
    let sites: Vec<_> = a
        .step_evidence(a.revision(), &step)
        .unwrap_or_else(|r| panic!("{r}"))
        .into_iter()
        .filter(|e| matches!(e.fact, Fact::CallSites { .. }))
        .flat_map(|e| e.at)
        .collect();
    let opens = |file: &str| -> Vec<Option<String>> {
        let of = |w: &Where| match w {
            Where::Site { module, opens, .. } if module == file => {
                Some(opens.as_ref().map(|f| f.library.clone()))
            }
            _ => None,
        };
        sites.iter().filter_map(of).collect()
    };
    let plain = opens("libSceTiny.sprx");
    assert!(!plain.is_empty(), "{sites:?}");
    assert!(plain.iter().all(Option::is_none), "{plain:?}");
    // The control: the same call in the native file, which the library is measured from.
    let native = opens("libSceTiny.native.sprx");
    assert!(!native.is_empty(), "{sites:?}");
    assert!(
        native.iter().all(|l| l.as_deref() == Some(PLAIN)),
        "{native:?}"
    );
}

#[test]
fn a_library_measured_from_its_plain_file_does_not_open_a_site_of_the_native_one() {
    // A project measured the library before its store had the native file.
    let w = World::new(false);
    w.measure(PLAIN);
    w.measure(CALLER);
    let lib = module_cache::firmware_dir(&w.store, "ps5", FIRMWARE).join(SYSTEM_LIB);
    let flags = &["-falign-functions=256"];
    let built = sce::build_caller_ps5_as(&w.dir.join("late"), flags, CALLER).expect("built");
    std::fs::copy(built, lib.join("libSceTinyCaller.native.sprx")).expect("copy");
    let a = w.open();
    let found = sites(&a, CALLED);
    let opened = |file: &str| -> std::collections::BTreeSet<String> {
        let of = found.iter().filter(|(_, s)| s.image == file);
        of.map(|(_, s)| {
            let f = s.opens.as_ref().expect("in a function");
            assert_eq!(
                (Some(file.to_string()), true),
                read_at(&a, f, s.at),
                "{s:?}"
            );
            f.library.clone()
        })
        .collect()
    };
    let native = "libSceTinyCaller.native.sprx";
    let image = SystemImage { path: at(native) }.library();
    assert_eq!([image], opened(native).into_iter().collect::<Vec<_>>()[..]);
    // The control: the file that it is measured from.
    let plain = opened("libSceTinyCaller.sprx");
    assert_eq!([CALLER], plain.iter().collect::<Vec<_>>()[..]);

    // Another file under the measured one's name is not the one measured: its sites open it as it
    // is, and no address of the measurement is read in it.
    std::fs::copy(lib.join(native), lib.join("libSceTinyCaller.sprx")).expect("copy");
    std::fs::remove_file(lib.join(native)).expect("removed");
    let a = w.open();
    let file = "libSceTinyCaller.sprx";
    let image = SystemImage { path: at(file) }.library();
    for (_, s) in sites(&a, CALLED).iter().filter(|(_, s)| s.image == file) {
        let f = s.opens.as_ref().expect("in a function");
        assert_eq!(image, f.library);
        assert_eq!(
            (Some(file.to_string()), true),
            read_at(&a, f, s.at),
            "{s:?}"
        );
    }
}

#[test]
fn a_library_s_own_call_in_a_system_image_opens_that_image() {
    // libSceTinyPlain_sys.sprx exports libSceTinyPlain too, and is measured with it.
    let w = World::new(false);
    let lib = module_cache::firmware_dir(&w.store, "ps5", FIRMWARE).join(SYSTEM_LIB);
    let flags = &[
        "-fasynchronous-unwind-tables",
        "-Wl,--eh-frame-hdr",
        "-falign-functions=256",
    ];
    let built = sce::build_ps5_exporting_as(&w.dir.join("sys"), flags, &[], ALONE).expect("built");
    let sys = "libSceTinyPlain_sys.sprx";
    std::fs::copy(built, lib.join(sys)).expect("copy");
    w.measure(ALONE);
    let a = w.open();
    let f = FunctionId::base(ALONE, atlas_shared::nid(CALLED));
    let found = a
        .call_sites(a.revision(), &f)
        .unwrap_or_else(|r| panic!("{r}"));
    let own = found.groups.iter().find(|g| g.source == SiteSource::Own);
    let mut opened = std::collections::BTreeSet::new();
    for s in &own.expect("its own sites").sites {
        let f = s.opens.as_ref().expect("in a function");
        assert_eq!((Some(s.image.clone()), true), read_at(&a, f, s.at), "{s:?}");
        opened.insert((f.library.clone(), f.image.clone()));
    }
    // The control: a site of the base image needs no image in its id.
    let id = |image: Option<&str>| (ALONE.to_string(), image.map(String::from));
    assert_eq!(
        std::collections::BTreeSet::from([id(None), id(Some(sys))]),
        opened
    );
}

/// The code of the file at the console path `path`, asked by its id, or why it is refused.
fn code_of(a: &App, library: &str, function: &str) -> Result<atlas_api::Listing, String> {
    let f = FunctionId::base(library, function);
    a.listing(a.revision(), &f).map_err(|r| r.to_string())
}

#[test]
fn an_id_by_a_path_reads_a_system_library_s_file_and_no_other() {
    let w = World::new(true);
    w.measure(PLAIN);
    // Each path below leads to a file that is there and that reads.
    let root = module_cache::firmware_dir(&w.store, "ps5", FIRMWARE);
    let built = root.join(SYSTEM_LIB).join("libSceTinyCaller.sprx");
    std::fs::create_dir_all(root.join(SYSTEM_LIB).join("deeper")).expect("mkdir");
    std::fs::create_dir_all(root.join("system/other")).expect("mkdir");
    for file in [
        root.join(SYSTEM_LIB).join("deeper/a.sprx"),
        root.join("system/other/a.sprx"),
        root.join("a.sprx"),
        w.store.join("a.sprx"),
        w.dir.join("a.sprx"),
    ] {
        std::fs::copy(&built, file).expect("copy");
    }
    let a = w.open();
    a.function_list(a.revision(), &ListQuery::of(PLAIN))
        .unwrap_or_else(|r| panic!("{r}"));
    let nid = atlas_shared::nid("sceTinyCallerOne");
    let outside = w.dir.join("a.sprx").display().to_string();
    for path in [
        "/system/common/lib/deeper/a.sprx",
        "/system/common/lib/../other/a.sprx",
        "/system/common/lib/deeper/../libSceTinyCaller.sprx",
        "/system/common/lib/..",
        "/system/common/lib/",
        "/system/common/lib//libSceTinyCaller.sprx",
        "/system/other/a.sprx",
        "/a.sprx",
        "/../../../a.sprx",
        "/../../../../a.sprx",
        outside.as_str(),
    ] {
        let library = SystemImage { path: path.into() }.library();
        let why = code_of(&a, &library, &nid).expect_err(path);
        assert!(
            why.contains("is no image of a system library"),
            "{path}: {why}"
        );
    }
    // The control: the same file by its own path.
    let library = SystemImage {
        path: at("libSceTinyCaller.sprx"),
    };
    let l = code_of(&a, &library.library(), &nid).unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(Some("libSceTinyCaller.sprx"), l.image.as_deref());

    // A file that is not there is refused by its path on the console, not by the store's.
    let store = w.store.display().to_string();
    let absent = SystemImage {
        path: at("libSceAbsent.sprx"),
    };
    let corpus = CorpusImage {
        corpus: "npxs".into(),
        image: "NPXS99999/eboot.bin".into(),
    };
    for (library, said) in [
        (
            absent.library(),
            "the store has no /system/common/lib/libSceAbsent.sprx for ps5 firmware 7.00",
        ),
        (
            corpus.library(),
            "NPXS99999/eboot.bin of the corpus npxs: No such file",
        ),
    ] {
        let why = code_of(&a, &library, &nid).expect_err("refused");
        assert!(why.contains(said), "{why}");
        assert!(!why.contains(&store), "{why}");
    }
}

#[test]
fn the_banner_of_a_file_s_code_is_true_for_each_file() {
    let w = World::new(true);
    w.measure(PLAIN);
    let a = w.open();
    a.function_list(a.revision(), &ListQuery::of(PLAIN))
        .unwrap_or_else(|r| panic!("{r}"));
    // The file that a library is measured from, the one beside it, and one that an unmeasured
    // library's name opens.
    for file in [
        "libSceTiny.native.sprx",
        "libSceTiny.sprx",
        "libSceTinyCaller.native.sprx",
    ] {
        let id = SystemImage { path: at(file) }.library();
        let name = if file.starts_with("libSceTinyCaller") {
            "sceTinyCallerOne"
        } else {
            CALLED
        };
        let l = code_of(&a, &id, &atlas_shared::nid(name)).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(Some(file), l.image.as_deref());
        let banner = l.banner.expect("read only");
        assert!(
            banner.contains(file) && banner.contains("read only"),
            "{banner}"
        );
        assert!(!banner.contains("not measured"), "{banner}");
        assert!(!banner.contains("another file is read"), "{banner}");
    }
    // Nor does a call followed in the file that is measured.
    let own = sites(&a, CALLED);
    let caller = own
        .iter()
        .filter_map(|(_, s)| s.opens.as_ref())
        .find(|f| f.library == PLAIN)
        .expect("a call in the measured file");
    let path = at("libSceTiny.native.sprx");
    let f = FunctionId::base(SystemImage { path }.library(), caller.function.clone());
    let c = a
        .function_c(a.revision(), &f)
        .unwrap_or_else(|r| panic!("{r}"));
    let followed = c
        .lines
        .iter()
        .enumerate()
        .flat_map(|(line, l)| (0..l.calls.len()).map(move |call| (line, call)))
        .find_map(|(line, call)| {
            let function = f.clone();
            let call = CallAt {
                function,
                line,
                call,
            };
            match a.follow(a.revision(), View::C, &call) {
                Ok(Followed::Place { message, .. }) => Some(message),
                _ => None,
            }
        });
    let said = format!(
        "libSceTiny.native.sprx: {}: its code, read-only",
        atlas_shared::nid(CALLED)
    );
    assert_eq!(Some(said), followed);

    // The control: by a library's name, one that nothing measures is said to be so.
    let l = code_of(&a, CALLER, &atlas_shared::nid("sceTinyCallerOne"));
    let banner = l.unwrap_or_else(|why| panic!("{why}")).banner;
    assert!(banner.is_some_and(|b| b.contains("is not measured")));
}

#[test]
fn nothing_but_the_code_of_a_file_is_answered() {
    let w = World::new(true);
    w.measure(PLAIN);
    let mut a = w.open();
    a.function_list(a.revision(), &ListQuery::of(PLAIN))
        .unwrap_or_else(|r| panic!("{r}"));
    let nid = atlas_shared::nid("sceTinyCallerOne");
    let system = SystemImage {
        path: at("libSceTinyCaller.sprx"),
    };
    let corpus = CorpusImage {
        corpus: "npxs".into(),
        image: "NPXS99999/eboot.bin".into(),
    };
    for library in [system.library(), corpus.library()] {
        let f = FunctionId::base(library.clone(), nid.clone());
        let r = a.revision();
        let range = atlas_api::AssemblyRange {
            library: library.clone(),
            image: None,
            address: 0,
            count: None,
            end: None,
        };
        let said = |r: Refusal| r.to_string();
        let mut answers = vec![
            a.function_list(r, &ListQuery::of(&library)).err().map(said),
            a.assembly_range(r, &range).err().map(said),
            a.layouts(r, &library).err().map(said),
            a.module_state(r, &library).err().map(said),
            a.code_pairs(r, &f, "ps4").err().map(said),
            a.next_function(r, std::slice::from_ref(&library))
                .err()
                .map(said),
        ];
        // Of a file that reads: the corpus's is not in this store.
        if library == system.library() {
            let submitted = a.submit_function(SubmitFunction {
                against: r,
                function: f.clone(),
                model: "a-model".into(),
                batch: Edit::Batch {
                    edits: vec![Edit::Doc {
                        function: f.clone(),
                        param: None,
                        text: "Invented.".into(),
                        source: atlas_api::Source::Measurement {
                            fact: "invented".into(),
                        },
                        also: Vec::new(),
                    }],
                },
            });
            answers.push(submitted.err().map(|r| format!("{r:?}")));
        }
        for (i, why) in answers.into_iter().enumerate() {
            let why = why.unwrap_or_else(|| panic!("{library}: question {i} is answered"));
            assert!(
                why.contains(&format!("{library} is read only")),
                "question {i}: {why}"
            );
            assert!(!why.contains("names file"), "{why}");
        }
    }
    // The control: a library of the project is answered.
    a.layouts(a.revision(), PLAIN)
        .unwrap_or_else(|r| panic!("{r}"));
    a.module_state(a.revision(), PLAIN)
        .unwrap_or_else(|r| panic!("{r}"));
}

#[test]
fn a_library_s_name_opens_a_site_only_in_the_image_of_the_firmware_shown() {
    // Both libraries are measured at two firmwares, and the caller's code differs. The project
    // needs the older one.
    let w = World::new(false);
    let lib = w.dir.join("dump-newer").join(SYSTEM_LIB);
    std::fs::create_dir_all(&lib).expect("mkdir");
    let flags = &["-falign-functions=256"];
    let built = sce::build_caller_ps5_as(&w.dir.join("newer"), flags, CALLER).expect("built");
    std::fs::copy(built, lib.join("libSceTinyCaller.sprx")).expect("copy");
    let same = w.dir.join("dump").join(SYSTEM_LIB).join("libSceTiny.sprx");
    std::fs::copy(same, lib.join("libSceTiny.sprx")).expect("copy");
    let read = &atlas_app::commands::store::read_dump;
    Store::open(&w.store)
        .and_then(|s| s.add_firmware(&w.dir.join("dump-newer"), "ps5", "8.00", read))
        .expect("a second firmware");
    let needs = |firmware: &str| {
        let mut p = Project::open(&w.project).expect("the project");
        p.file.store.needs = vec![format!("ps5/firmware/{firmware}")];
        p.save().expect("saved");
    };
    let measure = || {
        w.measure(PLAIN);
        w.measure(CALLER);
    };
    measure();
    let older = w.dir.join("older");
    std::fs::create_dir_all(&older).expect("mkdir");
    for library in [PLAIN, CALLER] {
        std::fs::rename(w.root().join(library), older.join(library)).expect("moved");
    }
    needs("8.00");
    measure();
    std::fs::create_dir_all(w.root().join("firmware")).expect("mkdir");
    std::fs::rename(older, w.root().join("firmware").join(FIRMWARE)).expect("moved");
    // Under the library's own name a site opens the code of the firmware shown, so a site has that
    // name only where its address is in that code.
    let by_name = |firmware: &str| {
        needs(firmware);
        let a = atlas_app::commands::project::open_read_only_on(
            &w.project,
            Some("ps5"),
            Some(firmware),
            &w.locator(),
            Ok(support::settings()),
        )
        .unwrap_or_else(|e| panic!("{e}"))
        .app;
        let found = sites(&a, CALLED);
        let of_caller = found
            .iter()
            .filter(|(_, s)| s.image == "libSceTinyCaller.sprx");
        let named: Vec<_> = of_caller
            .filter_map(|(_, s)| Some((s.opens.as_ref()?, s.at)))
            .filter(|(f, _)| f.library == CALLER)
            .collect();
        for (f, at) in &named {
            assert!(read_at(&a, f, *at).1, "{firmware}: {f:?} has no {at:#x}");
        }
        named.len()
    };
    by_name(FIRMWARE);
    // The control: at the newer firmware the sites open by the name.
    assert!(by_name("8.00") > 0);
}
