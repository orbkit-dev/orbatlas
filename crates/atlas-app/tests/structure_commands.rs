// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-8: the session's remaining edits through atlas-api, over the synthetic project of
//! atlas_app::tiny: a structure judged ready and unsure, a field removed, FreeBSD's layout taken
//! and two candidate ranges merged, each by identity against a revision, refused naming its field,
//! and undone and redone through the history. Every check with its control.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_api::{Applied, Atlas, Command, Edit, Refusal, Revision};
use atlas_app::tiny;

/// The project, built once.
fn scratch() -> &'static Path {
    static SCRATCH: OnceLock<PathBuf> = OnceLock::new();
    SCRATCH.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("atlas-app-structure-{}", std::process::id()));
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
    })
}

fn open() -> atlas_app::api::App {
    tiny::open(scratch(), &support::settings()).unwrap_or_else(|e| panic!("{e}"))
}

/// The structure tiny's names/ binds: TinyObject, sceTinyPassesField's arg0.
fn bound() -> String {
    format!(
        "{}:{}:arg0",
        tiny::TINY,
        atlas_shared::nid("sceTinyPassesField")
    )
}

fn send(app: &mut atlas_app::api::App, edit: Edit) -> Result<Applied, Refusal> {
    let against = app.revision();
    app.command(Command { against, edit })
}

fn field_of(r: &Result<Applied, Refusal>) -> Option<&str> {
    match r {
        Err(Refusal::Refused { field, .. }) => field.as_deref(),
        _ => None,
    }
}

#[test]
fn a_structure_is_judged_ready_and_unsure_by_its_layout_and_undone() {
    let mut app = open();
    let key = bound();
    let r1 = app.revision();
    let l = app.layout(r1, &key).expect("the layout");
    assert!(!l.ready && !l.unsure, "{l:?}");
    // Control: setting the current target again keeps it false; Undo restores the same state.
    let again = send(
        &mut app,
        Edit::StructureReady {
            layout: key.clone(),
            ready: false,
        },
    );
    again.expect("the explicit false target is already held");
    assert!(!app.layout(app.revision(), &key).expect("unchanged").ready);
    send(&mut app, Edit::Undo).expect("undo repeated target");
    let r1 = app.revision();
    let applied = send(
        &mut app,
        Edit::StructureReady {
            layout: key.clone(),
            ready: true,
        },
    )
    .expect("ready");
    let r2 = applied.revision;
    assert_eq!(r2, Revision(r1.0 + 1));
    assert!(app.layout(r2, &key).expect("the layout").ready);
    // The revision before is stale.
    assert_eq!(app.layout(r1, &key).err(), Some(Refusal::Stale { now: r2 }));
    assert_eq!(
        app.command(Command {
            against: r1,
            edit: Edit::StructureUnsure {
                layout: key.clone(),
                unsure: true,
            },
        })
        .err(),
        Some(Refusal::Stale { now: r2 })
    );
    send(
        &mut app,
        Edit::StructureUnsure {
            layout: key.clone(),
            unsure: true,
        },
    )
    .expect("unsure");
    let now = app.revision();
    let l = app.layout(now, &key).expect("the layout");
    assert!(l.ready && l.unsure, "{l:?}");
    // Undo takes the doubt back, then the judgement; Redo does the judgement again.
    send(&mut app, Edit::Undo).expect("undone");
    let l = app.layout(app.revision(), &key).expect("the layout");
    assert!(l.ready && !l.unsure, "{l:?}");
    send(&mut app, Edit::Undo).expect("undone");
    assert!(!app.layout(app.revision(), &key).expect("the layout").ready);
    send(&mut app, Edit::Redo).expect("redone");
    assert!(app.layout(app.revision(), &key).expect("the layout").ready);
    // Control: a layout no structure is bound to cannot be judged.
    let unbound = format!(
        "{}:{}:arg0",
        tiny::TINY,
        atlas_shared::nid("sceTinyTakesPath")
    );
    let before = app.revision();
    assert!(send(
        &mut app,
        Edit::StructureReady {
            layout: unbound,
            ready: true,
        },
    )
    .is_err());
    assert_eq!(app.revision(), before);
}

#[test]
fn a_field_is_removed_by_its_index_and_one_not_there_is_refused() {
    let mut app = open();
    let key = bound();
    let before = app.layout(app.revision(), &key).expect("the layout").fields;
    assert!(!before.is_empty());
    let refused = send(
        &mut app,
        Edit::RemoveField {
            layout: key.clone(),
            index: before.len() + 5,
        },
    );
    assert_eq!(field_of(&refused), Some("index"), "{refused:?}");
    send(
        &mut app,
        Edit::RemoveField {
            layout: key.clone(),
            index: 0,
        },
    )
    .expect("removed");
    let after = app.layout(app.revision(), &key).expect("the layout").fields;
    assert!(!after.iter().any(|f| f.name == before[0].name), "{after:?}");
    send(&mut app, Edit::Undo).expect("undone");
    let back = app.layout(app.revision(), &key).expect("the layout").fields;
    assert_eq!(back, before);
}

#[test]
fn freebsd_s_layout_and_a_merge_are_refused_where_tiny_offers_neither() {
    let mut app = open();
    let key = bound();
    let at = app.revision();
    // tiny's arguments have no FreeBSD prototype: nothing is proposed, and taking it is refused.
    assert_eq!(app.layout(at, &key).expect("the layout").freebsd, None);
    assert!(send(&mut app, Edit::TakeFreebsd { layout: key }).is_err());
    assert_eq!(app.revision(), at);
    // tiny's two candidate ranges do not meet: the merge names the boundary that is not there.
    let ranges = app.module_state(at, tiny::TINY).expect("module state");
    let (a, b) = (&ranges[0], &ranges[1]);
    assert_ne!(a.end, b.start, "tiny's ranges meet: {ranges:?}");
    let function = app
        .functions()
        .into_iter()
        .map(|(f, _)| f)
        .find(|f| f.library == tiny::TINY)
        .expect("an export");
    let source = app
        .range_steps(at, tiny::TINY, a.start, a.end)
        .expect("its steps")
        .sources[0]
        .pick
        .clone();
    let merge = |middle| Edit::MergeRanges {
        function: function.clone(),
        start: a.start,
        middle,
        end: b.end,
        name: "TinyMerged".into(),
        source: source.clone(),
    };
    let refused = send(&mut app, merge(a.end));
    assert_eq!(field_of(&refused), Some("middle"), "{refused:?}");
    assert_eq!(app.revision(), at);
}

/// The fake and the backend must both expose the two named stretches to Module state's
/// image_structures query. Control: the first command alone cannot create the second name.
#[test]
fn two_named_stretches_have_the_same_batch_effect_in_app_and_fake() {
    use atlas_fake::{typed, Fake};
    let mut fake = Fake::tiny();
    let edits: Vec<_> = [
        (0x10030, 4, typed::GLOBAL),
        (0x10034, 12, typed::GLOBAL_FIELD),
    ]
    .into_iter()
    .map(|(address, bytes, label)| {
        fake.recording()
            .commands
            .iter()
            .find_map(|(e, answer)| match e {
                Edit::Global { at, size, name, .. }
                    if *at == address && *size == bytes && name == label && answer.is_ok() =>
                {
                    Some(e.clone())
                }
                _ => None,
            })
            .expect("recorded stretch")
    })
    .collect();
    let Edit::Global { function, .. } = &edits[0] else {
        unreachable!()
    };
    let function = function.clone();
    let mut app = open();
    let run = |a: &mut dyn Atlas, edit| {
        a.command(Command {
            against: a.revision(),
            edit,
        })
    };
    for a in [&mut app as &mut dyn Atlas, &mut fake] {
        let before = a.image_structures(a.revision(), &function).expect("before");
        run(a, edits[0].clone()).expect("first only");
        let control = a
            .image_structures(a.revision(), &function)
            .expect("control");
        assert!(control.structures.iter().any(|s| s.name == typed::GLOBAL));
        assert!(!control
            .structures
            .iter()
            .any(|s| s.name == typed::GLOBAL_FIELD));
        run(a, Edit::Undo).expect("reset");
        let revision = a.revision();
        run(
            a,
            Edit::Batch {
                edits: edits.clone(),
            },
        )
        .expect("both");
        assert_eq!(revision.0 + 1, a.revision().0);
        assert_eq!(1, a.history(a.revision()).expect("history").undo.len());
        let after = a.image_structures(a.revision(), &function).expect("after");
        for (name, at, size) in [
            (typed::GLOBAL, 0x10030, 4),
            (typed::GLOBAL_FIELD, 0x10034, 12),
        ] {
            assert!(after
                .structures
                .iter()
                .any(|s| s.name == name && s.size == size && s.instances == 1));
            assert!(after.globals.iter().any(|g| g.name == name
                && g.at == at
                && g.size == size
                && g.structure.as_deref() == Some(name)));
        }
        run(a, Edit::Undo).expect("both undone");
        assert_eq!(
            before,
            a.image_structures(a.revision(), &function)
                .expect("restored")
        );
    }
}
