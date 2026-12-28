// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.78: ps5rs's names in a project, over tiny and a synthetic list, never the pinned one.
//! `external-ps5rs` writes the names of measured exports ps4libdoc does not give and `--check`s
//! them, and a library measured later gets its names from the same command; an export ps5rs alone
//! names is listed, found, proposed and said by that list's name, and ps4libdoc's stay. Every check
//! with its control.

mod support;

use std::path::{Path, PathBuf};

use atlas_api::{Atlas, By, Command, FunctionId, ListQuery, ListRow, StepState, StepTake};
use atlas_app::commands::external::{ps5rs, Ps5rs};
use atlas_app::tiny;
use atlas_shared::nid;

const COMMIT: &str = "9550000000000000000000000000000000000000";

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

/// The list: a name only it has, one ps4libdoc has too, one under a NID it does not hash to, and
/// one of a NID no measured library exports.
fn list(dir: &Path) -> atlas_external::ps5rs::At {
    let own = |name: &'static str| (nid(name), name);
    list_of(
        dir,
        &[
            own(tiny::TINY_LONE),
            own(tiny::TINY_FUNCTION),
            (nid(tiny::TINY_LONE_MISLISTED), "sceTinyLoneZ"),
            own("sceTinyNowhere"),
        ],
    )
}

/// A list of `rows`, each a name under a NID, in `dir`.
fn list_of(dir: &Path, rows: &[(String, &str)]) -> atlas_external::ps5rs::At {
    let mut text = "nid,nid_hex,name,library,derived,sources\n".to_string();
    for (id, name) in rows {
        text.push_str(&format!("{id},0x0,{name},x,0,invented\n"));
    }
    let file = dir.join("nids.csv");
    std::fs::write(&file, &text).expect("the list");
    atlas_external::ps5rs::At {
        file,
        commit: COMMIT.into(),
        path: "data/nids.csv".into(),
        sha256: atlas_shared::sha256(text.as_bytes()),
    }
}

/// `external-ps5rs` over `measured` with [`list`]: its exit code, and what it said.
fn run(dir: &Path, measured: &Path, check: bool) -> (i32, String) {
    let external = dir.join(tiny::REPO).join("external");
    run_with(list(dir), &external, measured, check)
}

fn run_with(
    list: atlas_external::ps5rs::At,
    external: &Path,
    measured: &Path,
    check: bool,
) -> (i32, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = ps5rs(
        &Ps5rs {
            list,
            out: Some(external.join("ps5rs")),
            measured: Some(measured.to_path_buf()),
            external: Some(external.join("ps4libdoc")),
            check,
        },
        &mut atlas_app::commands::Io {
            out: &mut out,
            err: &mut err,
        },
    );
    out.extend(err);
    (code, String::from_utf8(out).expect("text"))
}

fn names(file: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(file).expect("the names");
    let doc: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let names = doc["names"].as_object().expect("names");
    names.keys().cloned().collect()
}

fn f(name: &str) -> FunctionId {
    FunctionId::base(tiny::TINY, nid(name))
}

fn take(app: &atlas_app::api::App, f: &FunctionId) -> Option<StepTake> {
    app.steps(app.revision(), f)
        .unwrap_or_else(|r| panic!("{r}"))
        .steps
        .into_iter()
        .find(|s| s.kind == "name")
        .and_then(|s| s.take)
}

fn rows(app: &atlas_app::api::App, search: &str) -> Vec<ListRow> {
    let q = ListQuery {
        search: search.into(),
        ..ListQuery::of(tiny::TINY)
    };
    app.function_list(app.revision(), &q)
        .unwrap_or_else(|r| panic!("{r}"))
        .groups
        .into_iter()
        .flat_map(|g| g.rows)
        .collect()
}

/// One export measured under `root` as `library`, a function or an object as `kind` says.
fn measure(root: &Path, library: &str, kind: &str, name: &str) {
    let mut doc = serde_json::json!({
        "schema": atlas_format::schema::MEASURED,
        "library": library,
        "image": {"name": format!("{library}.sprx"),
                  "source_path": format!("/system/common/lib/{library}.sprx")},
        "functions": {},
        "objects": {},
    });
    doc[kind][nid(name)] = serde_json::json!({"nid": nid(name)});
    atlas_format::layout::write(
        &atlas_format::layout::library_dir(root, library),
        &doc,
        atlas_format::layout::Family::Library,
        &atlas_format::layout::unmeasured,
        None,
    )
    .unwrap_or_else(|e| panic!("{library}: {e}"));
}

/// The names taken are of every platform's exports, of an older firmware's, and of objects as of
/// functions. The controls: each root taken out, and the object, takes its one name with it.
#[test]
fn the_names_are_of_every_platform_firmware_and_kind_of_export() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let external = dir.join("external");
    for part in ["system", "system_ex"] {
        std::fs::create_dir_all(external.join("ps4libdoc").join(part)).expect("mkdir");
    }
    std::fs::write(
        external.join("ps4libdoc/known-names.json"),
        "{\"names\": {}}",
    )
    .expect("written");
    let measured = dir.join("measured");
    let ps4 = atlas_format::layout::root(&measured, "ps4");
    let exports = [
        (ps4.clone(), "libSceA", "functions", "sceNewest"),
        (
            ps4.join("firmware/9.00"),
            "libSceA",
            "functions",
            "sceOlder",
        ),
        (ps4, "libSceB", "objects", "sceObject"),
        (
            atlas_format::layout::root(&measured, "ps5"),
            "libSceA",
            "functions",
            "scePs5",
        ),
    ];
    let rows: Vec<(String, &str)> = exports.iter().map(|e| (nid(e.3), e.3)).collect();
    let taken = || {
        let (code, said) = run_with(list_of(&dir, &rows), &external, &measured, false);
        assert_eq!(code, 0, "{said}");
        names(&external.join("ps5rs/known-names.json"))
    };
    let sorted = |without: Option<&str>| {
        let mut ids: Vec<String> = exports
            .iter()
            .filter(|e| Some(e.3) != without)
            .map(|e| nid(e.3))
            .collect();
        ids.sort();
        ids
    };
    for (root, library, kind, name) in &exports {
        measure(root, library, kind, name);
    }
    assert_eq!(taken(), sorted(None));
    for (root, library, kind, name) in &exports {
        std::fs::remove_dir_all(atlas_format::layout::library_dir(root, library)).expect("removed");
        assert_eq!(taken(), sorted(Some(name)), "without {name}");
        measure(root, library, kind, name);
    }
}

/// ⚠ One test opens a project: a project open is the working directory (atlas_app::tiny).
#[test]
fn a_name_ps5rs_alone_gives_is_written_shown_and_taken_as_its() {
    let dir = project();
    let repo = dir.join(tiny::REPO);
    let measured = repo.join("measured");
    let file = repo.join("external/ps5rs/known-names.json");

    // No measured library: refused, and nothing is written.
    let (code, said) = run(&dir, &dir.join("nothing"), false);
    assert_eq!(code, 1);
    assert!(said.contains("no library is measured"), "{said}");
    assert!(!file.exists());

    // Before libSceTiny is measured its names are not taken; the same command takes them after.
    let away = dir.join("libSceTiny");
    let home = measured.join("ps4").join(tiny::TINY);
    std::fs::rename(&home, &away).expect("libSceTiny taken out");
    let (code, said) = run(&dir, &measured, false);
    assert_eq!(code, 0, "{said}");
    assert!(names(&file).is_empty(), "{said}");
    std::fs::rename(&away, &home).expect("libSceTiny measured");
    let (code, _) = run(&dir, &measured, true);
    assert_eq!(code, 1, "--check sees the library added");
    let (code, said) = run(&dir, &measured, false);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("1 whose name does not hash to its NID")
            && said.contains("1 of a NID no measured library exports")
            && said.contains("1 ps4libdoc names")
            && said.contains("1 name(s) kept"),
        "{said}"
    );
    assert_eq!(names(&file), [nid(tiny::TINY_LONE)]);

    // --check: the files as written pass; a byte changed, and a planted file, do not.
    assert_eq!(run(&dir, &measured, true).0, 0);
    let text = std::fs::read_to_string(&file).expect("read");
    std::fs::write(&file, format!("{text} ")).expect("changed");
    assert_eq!(run(&dir, &measured, true).0, 1);
    std::fs::write(&file, &text).expect("restored");
    let planted = file.with_file_name("planted.json");
    std::fs::write(&planted, "{}").expect("planted");
    assert_eq!(run(&dir, &measured, true).0, 1);
    std::fs::remove_file(&planted).expect("removed");

    // The project shows it by that name, and says whose it is.
    let by = By::Ps5rs {
        commit: COMMIT.into(),
    };
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let lone = f(tiny::TINY_LONE);
    let row = |app: &atlas_app::api::App, search: &str, f: &FunctionId| {
        rows(app, search).into_iter().find(|r| r.function == *f)
    };
    let listed = row(&app, "LoneA", &lone).expect("found by its name");
    assert_eq!(
        (listed.name.as_str(), listed.named, listed.listed.as_ref()),
        (tiny::TINY_LONE, false, Some(&by))
    );
    let proposed = take(&app, &lone).expect("a proposal");
    assert_eq!(proposed.value, tiny::TINY_LONE);
    // ps5rs's comes before sce_symbols', which lists it too.
    assert_eq!(proposed.by, [by]);
    assert!(
        proposed
            .from
            .iter()
            .any(|x| x.contains("ps5rs at") && x.contains(COMMIT) && x.contains(&lone.function)),
        "{:?}",
        proposed.from
    );
    // The controls: ps4libdoc's stays its own, and the name of another hash is nobody's.
    let both = row(&app, "", &f(tiny::TINY_FUNCTION)).expect("its row");
    assert_eq!(
        (both.name.as_str(), both.listed),
        (tiny::TINY_FUNCTION, None)
    );
    let first = take(&app, &f(tiny::TINY_FUNCTION)).expect("ps4libdoc's");
    assert!(matches!(first.by.as_slice(), [By::KnownName { .. }]));
    assert!(row(&app, "LoneZ", &f(tiny::TINY_LONE_MISLISTED)).is_none());

    // The evidence says the list and its commit; the control, ps4libdoc's own says neither.
    let session = atlas_app::Session::open(
        atlas_app::NamesPath::new(repo.join("names/libSceTiny.yaml")).expect("a names path"),
        &measured.join("ps4").join(tiny::TINY),
    )
    .and_then(|s| s.with_external(&repo.join("external/ps4libdoc")))
    .unwrap_or_else(|e| panic!("{e}"));
    let evidence = |name: &str| session.function_evidence(&nid(name)).join("\n");
    let theirs = evidence(tiny::TINY_LONE);
    assert!(
        theirs.contains("ps5rs name: sceTinyLoneA") && theirs.contains("ps5rs at 955000000000"),
        "{theirs}"
    );
    let own = evidence(tiny::TINY_FUNCTION);
    assert!(
        own.contains("ps4libdoc name:") && !own.contains("ps5rs"),
        "{own}"
    );

    // A proposal until a person takes it: then the row is theirs, and says no list.
    let against = app.revision();
    app.command(Command {
        against,
        edit: proposed.edit,
    })
    .unwrap_or_else(|r| panic!("{r}"));
    let taken = row(&app, "LoneA", &lone).expect("its row");
    assert_eq!((taken.named, taken.listed), (true, None));
    let steps = app
        .steps(app.revision(), &lone)
        .unwrap_or_else(|r| panic!("{r}"));
    let name = steps.steps.iter().find(|s| s.kind == "name").expect("name");
    assert_eq!(name.state, StepState::Done);
    drop(app);

    // names-report counts it apart, and every export once.
    let report = atlas_app::commands::names_report::report(
        &atlas_app::commands::names_report::NamesReport {
            firmware: dir.join("store/ps4/firmware/11.00"),
            root: repo.clone(),
        },
        &atlas_external::sce_symbols::At {
            dir: dir.join("sce-symbols"),
            commit: tiny::TINY_SCE_SYMBOLS_COMMIT.into(),
            files: vec!["ps4_names.txt".into(), "aerolib.csv".into()],
        }
        .read()
        .expect("reads"),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let of = report
        .rows
        .iter()
        .find(|r| r.library == tiny::TINY)
        .expect("libSceTiny's row");
    assert_eq!(of.ps5rs, 1, "{of:?}");
    assert_eq!(
        of.exports,
        of.yours + of.ps4libdoc + of.ps5rs + of.sce_symbols + of.none
    );

    // The control: without the file the row is the NID's, and sce_symbols' proposal is back.
    std::fs::remove_dir_all(repo.join("external/ps5rs")).expect("removed");
    let app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let bare = row(&app, "", &lone).expect("its row");
    assert_eq!((bare.name, bare.listed), (lone.function.clone(), None));
    let again = take(&app, &lone).expect("sce_symbols'");
    assert!(matches!(again.by.as_slice(), [By::SceSymbols { .. }]));
    drop(app);
    std::env::set_current_dir(Path::new("/")).ok();
}
