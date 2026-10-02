// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The Atlas trait over the session (ATL-5.10b), over the synthetic project of atlas_app::tiny
//! built once from tiny.c: atlas-fake's committed recording is what atlas-app answers, a query or
//! a command of another revision is stale, a refusal names its field, an edit is by identity, and
//! Undo and Redo go through the history. Every check with its control.
//!
//! ⚠ The project is the working directory while it is open (its paths are relative to it): every
//! test of this binary opens the same one.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_api::{Atlas, Command, CustomizeLocal, Edit, Refusal, Revision, Subject};
use atlas_app::tiny;
use atlas_fake::replay::{ask, differences, Questions};
use atlas_fake::Fake;

/// The project, built once.
fn scratch() -> &'static Path {
    static SCRATCH: OnceLock<PathBuf> = OnceLock::new();
    SCRATCH.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("atlas-app-tiny-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let out = dir.join("build");
        let (flags, also) = tiny::flags();
        let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
        let apart = out.join("unmeasured");
        let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
        let modules = tiny::Modules {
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

#[test]
fn atlas_fake_answers_the_committed_questions_as_atlas_app_does() {
    let committed = Fake::tiny().recording().clone();
    let q = Questions::of(&committed);
    let mut again = || -> Result<Box<dyn Atlas>, String> { Ok(Box::new(open())) };
    let asked = ask(&q, &mut again).unwrap_or_else(|e| panic!("{e}"));
    let d = differences(&committed, &asked);
    assert!(
        d.is_empty(),
        "atlas-app answers otherwise (run `cargo xtask record`):\n{}",
        d.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
    // Control: an answer of the recording perturbed is caught, a query's and a command's.
    let mut perturbed = committed.clone();
    perturbed.c[0].name.push_str("Perturbed");
    assert!(!differences(&perturbed, &asked).is_empty());
    let mut perturbed = committed;
    perturbed.commands[0].1 = Ok("perturbed".into());
    let d = differences(&perturbed, &asked);
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].starts_with("commands[0]"), "{d:?}");
}

/// The first local of the C of `sceTinyTakesPath`'s caller, and a Customize edit of it.
fn customize(app: &atlas_app::api::App, name: &str) -> CustomizeLocal {
    let at = app.revision();
    let form = app
        .recorded_local(at)
        .unwrap_or_else(|| panic!("no local in the C"));
    CustomizeLocal {
        local: form.local.clone(),
        name: name.into(),
        ty: form.ty.clone(),
        array: form.array,
        source: form.source.pick.clone(),
    }
}

trait Local {
    fn recorded_local(&self, at: Revision) -> Option<atlas_api::CustomizeForm>;
}

impl Local for atlas_app::api::App {
    fn recorded_local(&self, at: Revision) -> Option<atlas_api::CustomizeForm> {
        let f = atlas_api::FunctionId {
            library: tiny::TINY.into(),
            function: atlas_shared::nid(tiny::TINY_FUNCTION),
        };
        let c = self.function_c(at, &f).ok()?;
        let storage = c
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .find_map(|t| match &t.subject {
                Some(Subject::Local { storage }) => Some(storage.clone()),
                _ => None,
            })?;
        self.customize_form(
            at,
            &atlas_api::LocalId {
                function: f,
                storage,
            },
        )
        .ok()
    }
}

fn text_of(app: &atlas_app::api::App, name: &str) -> bool {
    let at = app.revision();
    let f = atlas_api::FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(tiny::TINY_FUNCTION),
    };
    let c = app.function_c(at, &f).expect("the C");
    c.lines
        .iter()
        .flat_map(|l| &l.tokens)
        .any(|t| t.text == name)
}

#[test]
fn an_edit_is_by_identity_against_a_revision_and_undone_and_redone() {
    let mut app = open();
    let r1 = app.revision();
    let edit = Edit::Local(customize(&app, "atlas_named"));
    let applied = app
        .command(Command {
            against: r1,
            edit: edit.clone(),
        })
        .expect("applied");
    let r2 = applied.revision;
    assert_eq!(r2, Revision(r1.0 + 1));
    assert!(text_of(&app, "atlas_named"), "the C names the local");
    // A query of the revision before is stale, and so is a command made against it; neither
    // changes anything.
    let f = atlas_api::FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(tiny::TINY_FUNCTION),
    };
    assert_eq!(
        app.function_c(r1, &f).err(),
        Some(Refusal::Stale { now: r2 })
    );
    assert_eq!(
        app.command(Command {
            against: r1,
            edit: Edit::Local(customize(&app, "atlas_other")),
        })
        .err(),
        Some(Refusal::Stale { now: r2 })
    );
    assert_eq!(app.revision(), r2);
    // Control: at the revision now the query is answered.
    assert!(app.function_c(r2, &f).is_ok());

    // Undo takes it back, Redo does it again, each a revision of its own.
    let h = app.history(r2).expect("the history");
    assert_eq!(h.undo.len(), 1, "{h:?}");
    let undone = app
        .command(Command {
            against: r2,
            edit: Edit::Undo,
        })
        .expect("undone");
    assert!(undone.message.starts_with("undone: "), "{}", undone.message);
    assert!(!text_of(&app, "atlas_named"), "the edit is taken back");
    let redone = app
        .command(Command {
            against: undone.revision,
            edit: Edit::Redo,
        })
        .expect("redone");
    assert!(text_of(&app, "atlas_named"), "the edit is done again");
    // Control: with nothing left to redo, a redo is refused and the revision stays.
    let now = redone.revision;
    assert!(matches!(
        app.command(Command {
            against: now,
            edit: Edit::Redo,
        }),
        Err(Refusal::Refused { .. })
    ));
    assert_eq!(app.revision(), now);
}

#[test]
fn a_refusal_names_its_field_and_takes_the_edit_back_whole() {
    let mut app = open();
    let r1 = app.revision();
    let bad = app.command(Command {
        against: r1,
        edit: Edit::Local(customize(&app, "1bad")),
    });
    assert!(
        matches!(&bad, Err(Refusal::Refused { field: Some(f), .. }) if f == "name"),
        "{bad:?}"
    );
    assert_eq!(app.revision(), r1, "a refusal changes nothing");
    assert!(app.history(r1).expect("history").undo.is_empty());
    // A command of two edits whose second is refused leaves nothing of the first.
    let returns = Edit::Returns {
        function: atlas_api::FunctionId {
            library: tiny::TINY.into(),
            function: atlas_shared::nid(tiny::TINY_PAGE),
        },
        ty: "int".into(),
        source: atlas_api::Source::Reading {
            image: "libSceTiny.sprx".into(),
            at: "zz".into(),
        },
        also: vec![],
    };
    let r = app.command(Command {
        against: r1,
        edit: returns,
    });
    assert!(
        matches!(&r, Err(Refusal::Refused { field: Some(f), .. }) if f == "source"),
        "{r:?}"
    );
    let unsaved = app
        .declaration(
            r1,
            &atlas_api::FunctionId {
                library: tiny::TINY.into(),
                function: atlas_shared::nid(tiny::TINY_PAGE),
            },
        )
        .expect("the declaration");
    assert!(
        !unsaved.parts.iter().any(|p| p.text.starts_with("int ")),
        "{unsaved:?}"
    );
    // Control: a good name is applied.
    assert!(app
        .command(Command {
            against: r1,
            edit: Edit::Local(customize(&app, "atlas_good")),
        })
        .is_ok());
}

/// The first recorded edit of `family` that atlas-app applied.
fn applied(family: &str) -> Edit {
    Fake::tiny()
        .recording()
        .commands
        .iter()
        .find(|(e, a)| e.family() == family && a.is_ok())
        .map(|(e, _)| e.clone())
        .unwrap_or_else(|| panic!("no {family} edit applied in the recording"))
}

#[test]
fn unsaved_names_each_file_an_edit_changed_and_none_once_it_is_undone_or_discarded() {
    let mut app = open();
    let at = app.revision();
    // Control: a project as opened holds nothing unsaved.
    assert!(app.unsaved(at).expect("answered").is_empty());
    let returns = applied("returns");
    app.command(Command {
        against: at,
        edit: returns,
    })
    .expect("applied");
    let at = app.revision();
    let u = app.unsaved(at).expect("answered");
    assert_eq!(u.libraries(), vec![tiny::TINY.to_string()]);
    assert_eq!(u.files[0].file, "names");
    assert!(
        u.files[0].parts.iter().any(|p| p.ends_with(" returns")),
        "{u:?}"
    );
    // ATL-20: an image structure is an annotations file's edit, and counted as one.
    app.command(Command {
        against: at,
        edit: applied("image_structure"),
    })
    .expect("applied");
    let at = app.revision();
    let u = app.unsaved(at).expect("answered");
    let kinds: Vec<&str> = u.files.iter().map(|f| f.file.as_str()).collect();
    assert_eq!(kinds, vec!["names", "annotations"], "{u:?}");
    app.command(Command {
        against: at,
        edit: Edit::Undo,
    })
    .expect("undone");
    let at = app.revision();
    assert_eq!(app.unsaved(at).expect("answered").files.len(), 1);
    app.command(Command {
        against: at,
        edit: Edit::Discard,
    })
    .expect("discarded");
    let at = app.revision();
    assert!(app.unsaved(at).expect("answered").is_empty());
}
