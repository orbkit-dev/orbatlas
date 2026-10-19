// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-59.5 (docs/ui/differences.md B5): an unnamed export is proposed a name found among its
//! image's strings that hashes to its NID, with where the string lies. Over tiny, whose
//! sceTinyLogs logs its own name (`-DTINY_LOGS_ITS_NAME`) and which no list names. A test module
//! names its exports plainly in its symbol string table, so every one would be found there: the
//! search leaves the symbol tables out, and the controls show it, and that the log string is what
//! proposes the name.

mod support;

use std::path::{Path, PathBuf};

use atlas_api::{Atlas, By, Command, Edit, FunctionId, ListQuery, StepState, Steps};
use atlas_app::tiny;

fn modules(out: &Path, flags: &[String], also: &[&str]) -> tiny::Modules {
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
    tiny::Modules {
        copy: None,
        shells: Vec::new(),
        ps5: None,
        tiny: sce(support::sce_module::build_exporting(out, &flags, also)),
        caller: sce(support::sce_module::build_caller(out)),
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
    }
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

/// Every function of tiny the queue lists.
fn functions(app: &atlas_app::api::App) -> Vec<FunctionId> {
    app.function_list(app.revision(), &ListQuery::of(tiny::TINY))
        .unwrap_or_else(|r| panic!("{r}"))
        .groups
        .into_iter()
        .flat_map(|g| g.rows)
        .map(|r| r.function)
        .collect()
}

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

fn elf(path: &Path) -> Vec<u8> {
    let raw = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    atlas_image::sce::unwrap_self(raw).unwrap_or_else(|e| panic!("{e}"))
}

/// ⚠ One test: a project open is the working directory (atlas_app::tiny).
#[test]
fn a_string_of_the_image_names_an_export_no_list_names() {
    let dir = std::env::temp_dir().join(format!("atlas-app-image-strings-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let (flags, also) = tiny::flags();
    let built = modules(&dir.join("build"), &flags, &also);
    // Control: tiny without the flag, whose log string is not its name.
    let plain_flags: Vec<String> = flags
        .iter()
        .filter(|f| *f != "-DTINY_LOGS_ITS_NAME")
        .cloned()
        .collect();
    assert_eq!(
        plain_flags.len() + 1,
        flags.len(),
        "tiny's flags log the name"
    );
    let plain = support::sce_module::build_exporting(
        &dir.join("plain"),
        &plain_flags.iter().map(String::as_str).collect::<Vec<_>>(),
        &also,
    )
    .unwrap_or_else(|e| panic!("{e}"));

    // The search over the image: the log string names sceTinyLogs, at an address of the image.
    let logs = atlas_shared::nid(tiny::TINY_STRING_NAMED);
    let syscalls = atlas_shared::nid("sceTinySyscalls");
    let with = elf(&built.tiny);
    let names = atlas_app::image_strings::names(&with, &[&logs, &syscalls])
        .unwrap_or_else(|e| panic!("{e}"));
    let at = names.get(&logs).expect("the log string").at;
    assert_eq!(names[&logs].name, tiny::TINY_STRING_NAMED);
    // Control: the module without the flag holds the name in no string of its code.
    let without = elf(&plain);
    assert!(atlas_app::image_strings::names(&without, &[&logs])
        .unwrap_or_else(|e| panic!("{e}"))
        .is_empty());
    // Control: a NID with no string gets none, though the symbol string table names the export
    // plainly, as the whole file's strings show: the symbol tables are left out.
    assert!(!names.contains_key(&syscalls), "{names:?}");
    let whole = atlas_choices::name_strings::names_from_strings(&without, &[&syscalls, &logs]);
    assert!(
        whole.iter().any(|n| n.name == "sceTinySyscalls")
            && whole.iter().any(|n| n.name == tiny::TINY_STRING_NAMED),
        "{whole:?}"
    );
    // Control: a string that hashes to no NID asked for proposes nothing.
    assert!(atlas_app::image_strings::names(&with, &[&syscalls])
        .unwrap_or_else(|e| panic!("{e}"))
        .is_empty());

    tiny::build(&dir, &built, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let named = f(tiny::TINY_STRING_NAMED);

    // The name step proposes the string, its source the image and the address.
    let take = name_take(&app, &named).expect("the string's proposal");
    assert_eq!(take.value, tiny::TINY_STRING_NAMED);
    assert_eq!(
        take.by,
        vec![By::SonyString {
            text: tiny::TINY_STRING_NAMED.into(),
            image: "libSceTiny.sprx".into(),
        }]
    );
    assert!(
        take.from.iter().any(|x| x.contains("libSceTiny.sprx")
            && x.contains(&format!("{at:#x}"))
            && x.contains(&named.function)),
        "{:?}",
        take.from
    );
    assert_eq!(
        take.edit,
        Edit::FunctionName {
            function: named.clone(),
            name: tiny::TINY_STRING_NAMED.into()
        }
    );
    // The queue finds it by the name proposed; control: not by one nothing proposes.
    assert!(found(&app, "TinyLogs", &named));
    assert!(!found(&app, "TinyLogz", &named));
    // It alone of tiny's exports is named by a string: every other export's name is in the
    // symbol string table only, and none of them is proposed from there.
    let by_string: Vec<FunctionId> = functions(&app)
        .into_iter()
        .filter(|g| {
            name_take(&app, g).is_some_and(|t| matches!(t.by.as_slice(), [By::SonyString { .. }]))
        })
        .collect();
    assert_eq!(by_string, vec![named.clone()]);
    assert_eq!(None, name_take(&app, &f("sceTinySyscalls")));
    // A list's name comes before a string's: sce_symbols' for sceTinyLoneA stands.
    assert!(matches!(
        name_take(&app, &f(tiny::TINY_LONE)).map(|t| t.by),
        Some(b) if matches!(b.as_slice(), [By::SceSymbols { .. }])
    ));

    // Taken in one edit: the name step done and its proposal gone.
    let against = app.revision();
    app.command(Command {
        against,
        edit: take.edit.clone(),
    })
    .unwrap_or_else(|r| panic!("{r}"));
    let s = steps(&app, &named);
    let name = s
        .steps
        .iter()
        .find(|s| s.kind == "name")
        .expect("a name step");
    assert_eq!(name.state, StepState::Done);
    assert!(name.take.is_none());
    assert_eq!(s.name, tiny::TINY_STRING_NAMED);
    drop(app);
    std::env::set_current_dir(std::env::temp_dir()).ok();
    std::fs::remove_dir_all(&dir).ok();
}
