// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-13 and ATL-31: the launcher's project over atlas_app::tiny, its own copy (the project is
//! the working directory while it is open). The project is cheap and carries no progress; the
//! progress is a query of its own, each library counted by the session's marks as its queue
//! counts it (ATL-78), unsaved edits included, never read from include/: the query answers at
//! once with what is still computing, building nothing it has not said is computing, a project without include/ (orbdata holds none) shows its
//! progress with no note, each library is computed once however often it is asked, and an edit
//! not saved changes it, its library alone computed again, its old progress shown meanwhile. The
//! notes of opening are the project's. Every check with its control.

mod support;

use std::path::PathBuf;

use atlas_api::{Atlas, Command, Edit, FormFor, FunctionId, ProjectProgress, Source};
use atlas_app::tiny;

fn build() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-summary-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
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

/// The progress once nothing is computing.
fn settled(app: &atlas_app::api::App) -> ProjectProgress {
    for _ in 0..10 {
        let p = app.progress(app.revision()).expect("the progress");
        if p.computing.is_empty() {
            return p;
        }
        app.settle_progress();
    }
    panic!("the progress is still computing");
}

fn tiny_progress(p: &ProjectProgress) -> (u32, f32) {
    let l = p
        .libraries
        .iter()
        .find(|l| l.library == tiny::TINY)
        .expect("the tiny library's progress");
    (l.entries, l.mean_percent)
}

#[test]
fn the_progress_is_computed_from_the_session_and_include_is_never_read() {
    let dir = build();
    let open = || tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));

    // Control first: with include/ there (as atlas_app::tiny writes it), the progress is shown.
    let with = open();
    let project = with.project(with.revision()).expect("the project");
    assert!(project.notes.is_empty(), "{:?}", project.notes);
    // Asked first, it answers at once: every library still computing, its marks not built.
    let start = std::time::Instant::now();
    let asked = with.progress(with.revision()).expect("the progress");
    eprintln!("the first progress answered in {:?}", start.elapsed());
    assert!(
        asked.computing.contains(&tiny::TINY.to_string()),
        "{asked:?}"
    );
    assert!(asked.libraries.is_empty(), "{asked:?}");
    let first = settled(&with);
    assert!(first.notes.is_empty(), "{:?}", first.notes);
    // ATL-55.10: each library's functions by group, every one counted once, and each set's
    // members by the groups of the libraries they are in.
    let tally = |p: &ProjectProgress| {
        p.libraries
            .iter()
            .find(|l| l.library == tiny::TINY)
            .map(|l| l.tally.clone())
            .expect("tiny's tally")
    };
    let listed: usize = with
        .function_list(with.revision(), &atlas_api::ListQuery::of(tiny::TINY))
        .expect("tiny's list")
        .groups
        .iter()
        .map(|g| g.rows.len())
        .sum();
    let counted: usize = tally(&first).groups.iter().map(|(_, n)| *n).sum();
    assert_eq!(counted, listed, "{:?}", tally(&first));
    let set = |p: &ProjectProgress| {
        p.sets
            .iter()
            .find(|s| s.set == tiny::SET)
            .cloned()
            .expect("the set counted")
    };
    let members: usize = set(&first).tally.groups.iter().map(|(_, n)| *n).sum();
    assert_eq!((members, set(&first).libraries), (3, 2));
    let (entries, _) = tiny_progress(&first);
    assert!(entries > 0, "progress is shown");

    // Without include/ (orbdata holds none) the project is the same: the progress is computed,
    // and no note says it could not be read.
    let include = dir.join(tiny::REPO).join("include");
    std::fs::remove_dir_all(&include).expect("include/ removed");
    let mut app = open();
    assert_eq!(project, app.project(app.revision()).expect("the project"));
    let p = settled(&app);
    assert_eq!(first, p, "include/ changes nothing");
    assert!(p.notes.is_empty(), "{:?}", p.notes);

    // Asked again at the same revision, no library's progress is computed again.
    let computed = app.progress_computed();
    assert!(computed.contains(&tiny::TINY.to_string()), "{computed:?}");
    for _ in 0..4 {
        assert_eq!(Ok(&p), app.progress(app.revision()).as_ref());
    }
    assert_eq!(computed, app.progress_computed(), "asked five times");

    // An edit not saved changes the progress at once, its library alone computed again; the
    // control is the progress before it.
    let names = std::fs::read_to_string(format!("names/{}.yaml", tiny::TINY)).expect("names");
    let function = FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(tiny::TINY_FUNCTION),
    };
    // Named, with the return type a names entry needs to be written, from the reading its form
    // offers.
    let run = |app: &mut atlas_app::api::App, edit: Edit| {
        let against = app.revision();
        app.command(Command { against, edit })
            .unwrap_or_else(|r| panic!("{r}"));
    };
    run(
        &mut app,
        Edit::FunctionName {
            function: function.clone(),
            name: tiny::TINY_FUNCTION.into(),
        },
    );
    let form = app
        .source_form(
            app.revision(),
            &FormFor::Part {
                function: function.clone(),
                part: "returns".into(),
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    let pick = form
        .kinds
        .iter()
        .find(|k| k.kind == "reading")
        .map(atlas_app::api::function::default_pick)
        .expect("a reading offered");
    run(
        &mut app,
        Edit::Returns {
            function,
            ty: "int".into(),
            source: Source::from_pick(&pick).unwrap_or_else(|e| panic!("{e:?}")),
            also: vec![],
        },
    );
    // Asked at once, the old progress is shown, its library said to be computing.
    let meanwhile = app.progress(app.revision()).expect("the progress, edited");
    assert_eq!(vec![tiny::TINY.to_string()], meanwhile.computing);
    assert_eq!(tiny_progress(&p), tiny_progress(&meanwhile));
    let edited = settled(&app);
    assert_ne!(
        tiny_progress(&p),
        tiny_progress(&edited),
        "the edit changes the progress"
    );
    // Control: the edit moves a member of the set, and the set's count with it.
    assert_ne!(
        set(&p).tally,
        set(&edited).tally,
        "the set did not follow the edit"
    );
    assert_ne!(tally(&p), tally(&edited));
    assert!(
        tiny_progress(&edited).1 > tiny_progress(&p).1,
        "{:?} -> {:?}",
        tiny_progress(&p),
        tiny_progress(&edited)
    );
    assert_eq!(
        vec![tiny::TINY.to_string()],
        app.progress_computed()[computed.len()..].to_vec(),
        "only the library edited is computed again"
    );
    assert_eq!(
        names,
        std::fs::read_to_string(format!("names/{}.yaml", tiny::TINY)).expect("names"),
        "nothing was saved"
    );
    // Undone, the progress is what it was.
    run(&mut app, Edit::Undo);
    run(&mut app, Edit::Undo);
    let undone = settled(&app);
    assert_eq!(tiny_progress(&p), tiny_progress(&undone));

    // ATL-55.10: a store is read before the project is pointed at it, nothing changed; one not
    // there is refused at its field. The firmware the names are for is fixed (11.7).
    let at = app.revision();
    let store = app
        .store_at(at, tiny::STORE)
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(store
        .firmwares()
        .contains(&("ps4".to_string(), "11.00".to_string())));
    assert_eq!(app.revision(), at, "a check changed the project");
    assert!(matches!(
        app.store_at(at, "/nowhere/at/all"),
        Err(atlas_api::Refusal::Refused { field: Some(f), .. }) if f == "store"
    ));
    let fixed = app.configure(atlas_api::Configure {
        against: at,
        change: atlas_api::ProjectChange::Firmware {
            platform: "ps4".into(),
            firmware: "9.00".into(),
        },
    });
    assert!(
        matches!(&fixed, Err(atlas_api::Refusal::Refused { field: Some(f), why }) if f == "firmware" && *why == atlas_api::firmware_fixed("ps4", "11.00")),
        "{fixed:?}"
    );
    // Control: the firmware it has is no change of it.
    assert!(app
        .configure(atlas_api::Configure {
            against: at,
            change: atlas_api::ProjectChange::Firmware {
                platform: "ps4".into(),
                firmware: "11.00".into(),
            },
        })
        .is_ok());

    // The notes of opening are the project's; the control is the project above, opened with none.
    let noted = open().noted(vec![
        "the data was made with another measuring digest".into()
    ]);
    let p = noted.project(noted.revision()).expect("the project");
    assert_eq!(
        vec!["the data was made with another measuring digest".to_string()],
        p.notes
    );
    std::env::set_current_dir(std::env::temp_dir()).ok();
    std::fs::remove_dir_all(&dir).ok();
}
