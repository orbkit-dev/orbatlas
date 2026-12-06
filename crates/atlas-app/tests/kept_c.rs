// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-84: a caller's C kept across runs in the app's cache, over a project of atlas_app::tiny of
//! this test's own and its synthetic retail title. A run reads the C an earlier one kept without
//! decompiling; a name changed since marks it and decompiles it again; another decompiling
//! code's entry is dropped; a file that does not read is ignored and said once. Every check with
//! its control.

mod support;

use std::path::{Path, PathBuf};

use atlas_api::{Atlas, Command, CorpusKind, Edit, FunctionC, FunctionId, SiteSource};
use atlas_app::api::App;
use atlas_app::launch::Inputs;
use atlas_app::tiny;

/// The project, built in a directory of this test's own.
fn project() -> atlas_testkit::temp::TempDir {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
    let modules = tiny::Modules {
        copy: None,
        shells: Vec::new(),
        ps5: None,
        tiny: sce(support::sce_module::build_exporting(&out, &flags, &also)),
        caller: sce(support::sce_module::build_caller(&out)),
        unmeasured: sce(support::sce_module::build_exporting_as(
            &apart,
            &[],
            &[],
            tiny::TINY_UNMEASURED,
        )),
        outer: sce(support::sce_module::build_caller_as(
            &apart,
            tiny::TINY_OUTER,
            tiny::TINY_UNMEASURED,
        )),
    };
    tiny::build(&dir, &modules, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    dir
}

/// The project at `dir` open, the callers' C kept in `cache` where one is given: a run of the app.
fn run(dir: &Path, cache: Option<&Path>) -> App {
    let repo = dir.join(tiny::REPO);
    std::env::set_current_dir(&repo).unwrap_or_else(|e| panic!("{}: {e}", repo.display()));
    let inputs = Inputs {
        c_cache: cache.map(Path::to_path_buf),
        ..tiny::inputs(&support::settings())
    };
    App::open(inputs, Some(PathBuf::from(tiny::STORE)), tiny::TINY, "tiny")
        .unwrap_or_else(|e| panic!("{e}"))
}

fn f(name: &str) -> FunctionId {
    FunctionId::base(tiny::TINY, atlas_shared::nid(name))
}

/// The function of the synthetic title that calls sceTinyTakesPath, as Call sites opens it.
fn caller(app: &App) -> FunctionId {
    let s = app
        .call_sites(app.revision(), &f(tiny::TINY_PAGE))
        .unwrap_or_else(|r| panic!("{r}"));
    let title = SiteSource::Corpus {
        corpus: tiny::TINY_TITLE.into(),
        kind: CorpusKind::Title {
            title: "CUSA99999".into(),
        },
    };
    s.groups
        .iter()
        .find(|g| g.source == title)
        .and_then(|g| g.sites.iter().find_map(|x| x.opens.clone()))
        .expect("a caller in the title")
}

fn c(app: &App, function: &FunctionId) -> FunctionC {
    app.function_c(app.revision(), function)
        .unwrap_or_else(|r| panic!("{r}"))
}

fn decompiled(app: &App) -> usize {
    app.built().1
}

/// Every file the cache holds.
fn files(cache: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for image in std::fs::read_dir(cache).into_iter().flatten().flatten() {
        for file in std::fs::read_dir(image.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            out.push(file.path());
        }
    }
    out.sort();
    out
}

/// A run reads the C an earlier run kept without decompiling it, shown at once by kept_c and
/// current. The control: a run with no cache decompiles it again.
fn a_restart_reads_the_kept_c(dir: &Path, cache: &Path) -> FunctionC {
    let app = run(dir, Some(cache));
    let caller = caller(&app);
    assert!(
        app.kept_c(app.revision(), &caller).is_err(),
        "nothing kept before"
    );
    let first = c(&app, &caller);
    assert_eq!(1, decompiled(&app));
    // Written when made, before the app closes.
    assert_eq!(1, files(cache).len(), "{:?}", files(cache));
    drop(app);

    let app = run(dir, Some(cache));
    let caller = self::caller(&app);
    let kept = app
        .kept_c(app.revision(), &caller)
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(first, kept, "the kept C is the C shown before");
    assert_eq!(0, decompiled(&app), "kept_c decompiles nothing");
    assert_eq!(Ok(true), app.kept_current(app.revision(), &caller));
    let alternate = FunctionId::in_image(
        caller.library.clone(),
        caller.function.clone(),
        "alternate-synthetic.sprx",
    );
    for why in [
        app.kept_c(app.revision(), &alternate).unwrap_err(),
        app.kept_current(app.revision(), &alternate).unwrap_err(),
    ] {
        assert!(matches!(why, atlas_api::Refusal::NotFound { ref why }
            if why.contains("has no measured image alternate-synthetic.sprx")));
    }
    // The same caller without the image resolved above, without decompiling.
    assert_eq!(first, c(&app, &caller));
    assert_eq!(0, decompiled(&app), "the C is read from the cache");
    // A function of a library is never kept.
    assert!(app.kept_c(app.revision(), &f(tiny::TINY_PAGE)).is_err());
    drop(app);

    // The control: no cache, decompiled again.
    let app = run(dir, None);
    let caller = self::caller(&app);
    assert!(app.kept_c(app.revision(), &caller).is_err());
    assert_eq!(first, c(&app, &caller));
    assert_eq!(1, decompiled(&app), "with no cache the C is decompiled");
    drop(app);

    // The image's file written again, its bytes the same: what is shown at once is found by the
    // file as it was, so not now; the C is still the one kept, by the image's sha256, and is kept
    // again for the file as it is.
    let eboot = dir
        .join("store/ps4/callers")
        .join(tiny::TINY_TITLE)
        .join("eboot.bin");
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
    std::fs::File::options()
        .write(true)
        .open(&eboot)
        .and_then(|f| f.set_modified(later))
        .unwrap_or_else(|e| panic!("{}: {e}", eboot.display()));
    let app = run(dir, Some(cache));
    let caller = self::caller(&app);
    assert!(app.kept_c(app.revision(), &caller).is_err(), "not at once");
    assert_eq!(first, c(&app, &caller));
    assert_eq!(0, decompiled(&app), "read by the image's sha256");
    drop(app);
    let app = run(dir, Some(cache));
    let caller = self::caller(&app);
    assert_eq!(Ok(first.clone()), app.kept_c(app.revision(), &caller));
    first
}

/// A name the libraries give the title changed since the C was kept: it is still shown, marked
/// not current, and decompiled again, then kept as now. The control: before the edit it is current
/// (the restart above).
fn a_changed_name_marks_it_and_decompiles_again(dir: &Path, cache: &Path, first: &FunctionC) {
    let mut app = run(dir, Some(cache));
    let caller = caller(&app);
    let at = app.revision();
    app.command(Command {
        against: at,
        edit: Edit::Returns {
            function: f(tiny::TINY_PAGE),
            ty: "long".into(),
            source: support::reading(&app, &f(tiny::TINY_PAGE)),
            also: vec![],
        },
    })
    .unwrap_or_else(|r| panic!("{r}"));
    let now = app.revision();
    assert_ne!(at, now);
    assert_eq!(
        Ok(first.clone()),
        app.kept_c(now, &caller),
        "still shown meanwhile"
    );
    assert_eq!(Ok(false), app.kept_current(now, &caller), "marked");
    assert_eq!(0, decompiled(&app));
    c(&app, &caller);
    assert_eq!(1, decompiled(&app), "decompiled again");
    assert_eq!(
        Ok(true),
        app.kept_current(now, &caller),
        "kept as it is now"
    );
}

/// An entry written by other decompiling code is dropped: not shown, decompiled again. The
/// control: the same entry under this code's digest is read (the restart above).
fn a_changed_decomp_digest_drops_it(dir: &Path, cache: &Path) {
    let file = files(cache).pop().expect("an entry");
    let text = std::fs::read_to_string(&file).expect("the entry");
    let mut doc: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    doc["decomp"] = "0".repeat(64).into();
    std::fs::write(&file, doc.to_string()).expect("written");
    let app = run(dir, Some(cache));
    let caller = caller(&app);
    assert!(app.kept_c(app.revision(), &caller).is_err(), "dropped");
    assert!(app.kept_current(app.revision(), &caller).is_err());
    c(&app, &caller);
    assert_eq!(1, decompiled(&app), "decompiled again");
    let project = app.project(app.revision()).expect("the project");
    assert!(
        !project.notes.iter().any(|n| n.contains("do not read")),
        "an entry of other code is no fault: {:?}",
        project.notes
    );
}

/// A file of the cache that does not read is ignored and said once, in the project's notes; the
/// others are read. The control: before it was planted nothing is said (the drop above).
fn a_corrupt_file_is_ignored_and_said_once(dir: &Path, cache: &Path) {
    let good = files(cache).pop().expect("an entry");
    let image = good.parent().expect("its image");
    std::fs::write(image.join(format!("{:016x}.json", 1)), b"{ not json").expect("written");
    std::fs::write(image.join(format!("{:016x}.json", 2)), b"").expect("written");
    let app = run(dir, Some(cache));
    let caller = caller(&app);
    assert!(app.kept_c(app.revision(), &caller).is_ok(), "the good one");
    c(&app, &caller);
    assert_eq!(0, decompiled(&app));
    let notes = app.project(app.revision()).expect("the project").notes;
    let said: Vec<&String> = notes.iter().filter(|n| n.contains("do not read")).collect();
    assert_eq!(1, said.len(), "said once: {notes:?}");
    assert!(said[0].starts_with("2 file(s)"), "{}", said[0]);
}

/// ATL-84's measure: how long reading a cache of 200 callers' C takes at start, each the
/// synthetic caller's entry under another address, its lines as they are and repeated 36 times
/// (about the size of a 220-line eboot.bin function's entry). Printed, not held to a bound.
fn time_200(cache: &Path) {
    let good = files(cache)
        .into_iter()
        .find(|p| std::fs::metadata(p).is_ok_and(|m| m.len() > 100))
        .expect("an entry");
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&good).expect("the entry")).expect("JSON");
    let digest = doc["decomp"].as_str().expect("its digest").to_string();
    let sha = doc["image_sha256"].as_str().expect("its image").to_string();
    for times in [1usize, 36] {
        let many = cache.with_file_name(format!("kept-c-200-{times}"));
        std::fs::remove_dir_all(&many).ok();
        std::fs::create_dir_all(many.join(&sha)).expect("made");
        let mut big = doc.clone();
        let lines = doc["c"]["lines"].as_array().expect("its lines").clone();
        big["c"]["lines"] = lines
            .iter()
            .cycle()
            .take(lines.len() * times)
            .cloned()
            .collect();
        let mut size = 0;
        for k in 0..200u64 {
            let mut d = big.clone();
            d["address"] = (0x10_0000 + k).into();
            let text = d.to_string();
            size = text.len();
            std::fs::write(
                many.join(&sha).join(format!("{:016x}.json", 0x10_0000 + k)),
                text,
            )
            .expect("written");
        }
        let start = std::time::Instant::now();
        let kept = atlas_app::commands::kept_c::Kept::load(&many, &digest);
        let took = start.elapsed();
        assert_eq!(200, kept.len());
        assert_eq!(None, kept.said());
        eprintln!("ATL-84: 200 kept callers' C of {size} bytes each read in {took:?}");
    }
}

#[test]
fn a_callers_c_is_kept_across_runs() {
    let dir = project();
    let cache = dir.join("kept-c");
    let first = a_restart_reads_the_kept_c(&dir, &cache);
    a_changed_name_marks_it_and_decompiles_again(&dir, &cache, &first);
    a_changed_decomp_digest_drops_it(&dir, &cache);
    a_corrupt_file_is_ignored_and_said_once(&dir, &cache);
    time_200(&cache);
    std::fs::remove_dir_all(&dir).ok();
}
