// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-74: a set's list holds its members from every library that measures one, each library's
//! part the library's own list narrowed to its members (one path), counted per library; the
//! library a query names is not read; the set's file is read each time. Over a project of
//! atlas_app::tiny of this test's own, since a set is written into it. Every check with its
//! control.

mod support;

use std::path::PathBuf;

use atlas_api::{Atlas, FunctionId, FunctionList, ListQuery, ListView};
use atlas_app::tiny;

/// The project, built in a directory of this test's own.
fn project(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("atlas-app-set-list-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
    let modules = tiny::Modules {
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

fn set(name: &str) -> ListQuery {
    ListQuery {
        set: Some(name.into()),
        ..ListQuery::default()
    }
}

fn list(app: &atlas_app::api::App, q: &ListQuery) -> FunctionList {
    app.function_list(app.revision(), q)
        .unwrap_or_else(|r| panic!("{r}"))
}

fn rows(l: &FunctionList) -> Vec<FunctionId> {
    l.groups
        .iter()
        .flat_map(|g| &g.rows)
        .map(|r| r.function.clone())
        .collect()
}

fn nid(library: &str, name: &str) -> FunctionId {
    FunctionId {
        library: library.into(),
        function: atlas_testkit::nid(name),
    }
}

#[test]
fn a_sets_list_is_each_librarys_own_narrowed_to_its_members() {
    let dir = project("one-path");
    let app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let l = list(&app, &set(tiny::SET));
    let members = [
        nid(tiny::TINY, tiny::TINY_FUNCTION),
        nid(tiny::TINY, tiny::TINY_PAGE),
        nid(tiny::TINY_CALLER, tiny::SET_CALLER),
    ];
    let mut listed = rows(&l);
    listed.sort();
    let mut want = members.to_vec();
    want.sort();
    assert_eq!(listed, want);
    let libraries: Vec<&str> = l.libraries.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(libraries, [tiny::TINY, tiny::TINY_CALLER]);
    for (library, tally) in &l.libraries {
        // Each library's part, group by group, is its own list's rows of the set, row for row.
        let own = list(&app, &ListQuery::of(library));
        for (g, mine) in l.groups.iter().zip(&own.groups) {
            assert_eq!(g.group, mine.group);
            let part: Vec<_> = g
                .rows
                .iter()
                .filter(|r| r.function.library == *library)
                .collect();
            let narrowed: Vec<_> = mine
                .rows
                .iter()
                .filter(|r| members.contains(&r.function))
                .collect();
            assert_eq!(part, narrowed, "{library}, {}", g.group);
            let counted = tally.groups.iter().find(|(id, _)| *id == g.group);
            assert_eq!(counted.map(|(_, n)| *n), Some(part.len()), "{library}");
        }
        // Control: the library's own list holds more than the set's part, and counts no library.
        assert!(rows(&own).len() > tally.groups.iter().map(|(_, n)| n).sum());
        assert!(own.libraries.is_empty());
    }
    // The library a set's query names is not read: the same answer from any.
    let named = ListQuery {
        library: tiny::TINY_OUTER.into(),
        ..set(tiny::SET)
    };
    assert_eq!(list(&app, &named), l);
    // A search over the whole set, by a NID: the caller's member alone.
    let searched = list(
        &app,
        &ListQuery {
            search: atlas_testkit::nid(tiny::SET_CALLER)[..5].to_string(),
            ..set(tiny::SET)
        },
    );
    assert_eq!(rows(&searched), [nid(tiny::TINY_CALLER, tiny::SET_CALLER)]);
    // A set's members are exports: the view of what the image does not export lists none.
    let internal = list(
        &app,
        &ListQuery {
            view: ListView::Internal,
            ..set(tiny::SET)
        },
    );
    assert!(rows(&internal).is_empty());
    // Control: that view of the library itself lists some.
    let internal = ListQuery {
        view: ListView::Internal,
        ..ListQuery::of(tiny::TINY)
    };
    assert!(!rows(&list(&app, &internal)).is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_sets_file_is_read_each_time_it_is_listed() {
    let dir = project("read-again");
    let app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let sets = dir.join(tiny::REPO).join("sets");
    let write = |text: &str| {
        let body = format!("schema {}\n{text}", atlas_choices::sets::SCHEMA);
        std::fs::write(sets.join("one.list"), body).expect("written");
    };
    write(&format!("{}:{}  the test\n", tiny::TINY, tiny::TINY_PAGE));
    let one = list(&app, &set("one"));
    assert_eq!(rows(&one), [nid(tiny::TINY, tiny::TINY_PAGE)]);
    assert_eq!(one.libraries.len(), 1);
    write(&format!(
        "{}:{}  the test\n{}:{}  the test\n",
        tiny::TINY,
        tiny::TINY_PAGE,
        tiny::TINY_CALLER,
        tiny::SET_CALLER
    ));
    let two = list(&app, &set("one"));
    assert_eq!(rows(&two).len(), 2);
    assert_eq!(two.libraries.len(), 2);
    // Control: an entry that names no export is refused, as every reader of a set refuses it.
    write("sceTinyNoSuchFunction  the test\n");
    assert!(app.function_list(app.revision(), &set("one")).is_err());
    std::fs::remove_dir_all(&dir).ok();
}
