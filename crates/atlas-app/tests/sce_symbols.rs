// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-65, decision-20: sce_symbols, a second list of names, feeds the name step's one proposal
//! beside ps4libdoc's. Over tiny's synthetic list (atlas_app::tiny::SCE_SYMBOLS), never the pinned
//! one: a name no other list gives is proposed with the commit and the hash as its source, and taken
//! in one edit; ps4libdoc's comes first, a person's names/ above both, and a line whose name does
//! not hash to the NID it lists proposes nothing; `names-report` counts the export as sce_symbols'
//! alone. Every check with its control.

mod support;

use std::path::{Path, PathBuf};

use atlas_api::{Atlas, By, Command, Edit, FunctionId, ListQuery, StepAt, StepState, Steps};
use atlas_app::tiny;

/// Plant only a marker of our own at the former fixture root. Never remove an existing leftover.
struct Stale {
    marker: PathBuf,
    made: bool,
}

impl Stale {
    fn plant() -> Self {
        let sibling = atlas_testkit::temp::TempDir::new().unwrap();
        let legacy = sibling
            .path()
            .parent()
            .unwrap()
            .join(format!("atlas-app-sce-symbols-{}", std::process::id()));
        let made = match std::fs::create_dir(&legacy) {
            Ok(()) => true,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => false,
            Err(error) => panic!("plant stale directory: {error}"),
        };
        let marker = legacy.join(sibling.path().file_name().unwrap());
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&marker)
            .unwrap();
        Self { marker, made }
    }
}

impl Drop for Stale {
    fn drop(&mut self) {
        std::fs::remove_file(&self.marker).unwrap();
        if self.made {
            std::fs::remove_dir(self.marker.parent().unwrap()).unwrap();
        }
    }
}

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

fn f(name: &str) -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(name),
    }
}

fn steps(app: &atlas_app::api::App, f: &FunctionId) -> Steps {
    app.steps(app.revision(), f)
        .unwrap_or_else(|r| panic!("{r}"))
}

fn name_take(app: &atlas_app::api::App, f: &FunctionId) -> Option<atlas_api::StepTake> {
    steps(app, f)
        .steps
        .into_iter()
        .find(|s| s.kind == "name")
        .and_then(|s| s.take)
}

/// Whether the queue, searched for `text`, lists `f`.
fn found(app: &atlas_app::api::App, text: &str, f: &FunctionId) -> bool {
    let q = ListQuery {
        search: text.into(),
        ..ListQuery::of(tiny::TINY)
    };
    app.function_list(app.revision(), &q)
        .unwrap_or_else(|r| panic!("{r}"))
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .any(|r| r.function == *f)
}

/// ⚠ One test: a project open is the working directory (atlas_app::tiny).
#[test]
fn sce_symbols_proposes_a_name_no_other_list_gives() {
    let stale = Stale::plant();
    let dir = project();
    assert_ne!(dir.path(), stale.marker.parent().unwrap());
    assert!(!dir.join(stale.marker.file_name().unwrap()).exists());
    // Control: reusing the old PID root would see the planted file.
    assert!(stale.marker.is_file());
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let lone = f(tiny::TINY_LONE);

    // The name step proposes sce_symbols' name, its source the commit and the hash.
    let take = name_take(&app, &lone).expect("sce_symbols' proposal");
    assert_eq!(take.value, tiny::TINY_LONE);
    assert_eq!(
        take.by,
        vec![By::SceSymbols {
            commit: tiny::TINY_SCE_SYMBOLS_COMMIT.into()
        }]
    );
    assert!(
        take.from.iter().any(|x| x.contains("sce_symbols at")
            && x.contains(tiny::TINY_SCE_SYMBOLS_COMMIT)
            && x.contains(&lone.function)),
        "{:?}",
        take.from
    );
    assert_eq!(
        take.edit,
        Edit::FunctionName {
            function: lone.clone(),
            name: tiny::TINY_LONE.into()
        }
    );
    // The card's Fill in carries the same.
    let at = steps(&app, &lone)
        .steps
        .iter()
        .position(|s| s.kind == "name")
        .expect("a name step");
    let fill = app
        .fill_in(
            app.revision(),
            &StepAt {
                function: lone.clone(),
                step: at,
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(fill.take.as_ref(), Some(&take));
    // The queue lists it by its NID (board Unnamed), and finds it by the name proposed.
    let row = app
        .function_list(app.revision(), &ListQuery::of(tiny::TINY))
        .unwrap_or_else(|r| panic!("{r}"))
        .groups
        .into_iter()
        .flat_map(|g| g.rows)
        .find(|r| r.function == lone)
        .expect("its row");
    assert_eq!(
        (row.name.as_str(), row.named),
        (lone.function.as_str(), false)
    );
    assert!(found(&app, "LoneA", &lone));
    // Control: a search for a name nothing proposes does not find it.
    assert!(!found(&app, "LoneZ", &lone));

    // ps4libdoc's name comes first where both lists name the NID.
    let second = name_take(&app, &f(tiny::TINY_FUNCTION)).expect("ps4libdoc's proposal");
    assert!(
        matches!(second.by.as_slice(), [By::KnownName { .. }]),
        "{:?}",
        second.by
    );
    // A person's names/ entry is above both: nothing is proposed for its name.
    assert_eq!(None, name_take(&app, &f(tiny::TINY_NAMED_LISTED)));
    // Control: aerolib.csv lists sceTinyLoneB's NID beside a name that does not hash to it.
    assert_eq!(None, name_take(&app, &f(tiny::TINY_LONE_MISLISTED)));

    // Taken in one edit: the name step done and its proposal gone.
    let against = app.revision();
    app.command(Command {
        against,
        edit: take.edit.clone(),
    })
    .unwrap_or_else(|r| panic!("{r}"));
    let s = steps(&app, &lone);
    let name = s
        .steps
        .iter()
        .find(|s| s.kind == "name")
        .expect("a name step");
    assert_eq!(name.state, StepState::Done);
    assert!(name.take.is_none());
    assert_eq!(s.name, tiny::TINY_LONE);
    drop(app);

    // names-report: every export of the store's firmware counted by the list naming it.
    let tiny_row = |list_dir: &Path| {
        let at = atlas_external::sce_symbols::At {
            dir: list_dir.to_path_buf(),
            commit: tiny::TINY_SCE_SYMBOLS_COMMIT.into(),
            files: vec!["ps4_names.txt".into(), "aerolib.csv".into()],
        };
        let r = atlas_app::commands::names_report::NamesReport {
            firmware: dir.join("store/ps4/firmware/11.00"),
            root: dir.join(tiny::REPO),
        };
        let report = atlas_app::commands::names_report::report(&r, &at.read().expect("reads"))
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(
            report.unread.is_empty() && report.disagree.is_empty(),
            "{report:?}"
        );
        report
            .rows
            .into_iter()
            .find(|r| r.library == tiny::TINY)
            .expect("libSceTiny's row")
    };
    let row = tiny_row(&dir.join("sce-symbols"));
    // sceTinyLoneA alone: sceTinyTakesMode is in names/, sceTinyPassesSecond ps4libdoc's.
    assert_eq!(row.sce_symbols, 1, "{row:?}");
    assert_eq!(row.both, 1, "{row:?}");
    assert_eq!(
        row.exports,
        row.yours + row.ps4libdoc + row.sce_symbols + row.none
    );

    // Control: with the list emptied, the same function is proposed nothing.
    let list = dir.join("sce-symbols/ps4_names.txt");
    std::fs::write(&list, "").expect("empty the list");
    let app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(None, name_take(&app, &lone));
    assert!(!found(&app, "LoneA", &lone));
    drop(app);
    let emptied = tiny_row(&dir.join("sce-symbols"));
    assert_eq!((emptied.sce_symbols, emptied.none), (0, row.none + 1));
    std::env::set_current_dir(Path::new("/")).ok();
    std::fs::remove_dir_all(&dir).ok();
    assert!(
        stale.marker.is_file(),
        "the fixture left the old root intact"
    );
}
