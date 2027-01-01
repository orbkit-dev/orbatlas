// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The Atlas trait over the session (ATL-5.10b), over the synthetic project of atlas_app::tiny
//! built once from tiny.c: atlas-fake's committed recording is what atlas-app answers, a query or
//! a command of another revision is stale, a refusal names its field, an edit is by identity, and
//! Undo and Redo go through the history. Every check with its control.
//!
//! ⚠ The project is the working directory while it is open (its paths are relative to it): every
//! test of this binary opens the same one, except saving tests, which use private copies.

#[path = "atlas/function_id.rs"]
mod function_id;
mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_api::{Atlas, Command, CustomizeLocal, Edit, Refusal, Revision, Subject};
use atlas_app::tiny;
use atlas_fake::replay::{ask, differences, Questions};
use atlas_fake::Fake;

/// The project, built once.
fn scratch() -> &'static Path {
    static SCRATCH: OnceLock<atlas_testkit::temp::TempDir> = OnceLock::new();
    SCRATCH.get_or_init(|| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let out = dir.join("build");
        let (flags, also) = tiny::flags();
        let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
        let apart = out.join("unmeasured");
        let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
        let modules = tiny::Modules {
            copy: Some(sce(support::sce_module::build_copy_as(
                &out.join("copy"),
                &tiny::copy_flags()
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                &tiny::TINY_COPY_EXPORTS,
                tiny::TINY_COPY,
            ))),
            shells: support::shells(&out),
            ps5: Some(sce(support::sce_module::build_ps5(
                &out.join("ps5"),
                &flags,
            ))),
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

/// A writable copy of the project; the shared fixture's modules and pages stay read-only.
struct PrivateProject(atlas_testkit::temp::TempDir);

impl PrivateProject {
    fn new(_name: &str) -> Self {
        let from = scratch().join("repo");
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let mut pending = vec![(from, dir.clone())];
        while let Some((from, to)) = pending.pop() {
            std::fs::create_dir_all(&to).expect("private fixture directory");
            for entry in std::fs::read_dir(from).expect("synthetic fixture") {
                let entry = entry.expect("fixture entry");
                let dest = to.join(entry.file_name());
                if entry.file_type().expect("fixture file type").is_dir() {
                    pending.push((entry.path(), dest));
                } else {
                    std::fs::copy(entry.path(), dest).expect("copy synthetic fixture");
                }
            }
        }
        Self(dir)
    }

    fn open(&self) -> atlas_app::api::App {
        let mut inputs = tiny::inputs(&support::settings());
        let shared = scratch().join("repo");
        inputs.root = self.0.clone();
        inputs.modules = shared.join(&inputs.modules);
        inputs.corpora = inputs.corpora.map(|p| shared.join(p));
        inputs.xrefs_cache = Some(self.0.join("cache/xrefs"));
        inputs.review_cache = Some(self.0.join("cache/review"));
        for (path, _) in &mut inputs.freebsd_pages {
            *path = shared.join(&*path);
        }
        inputs.settings.sce_symbols.dir = scratch().join("sce-symbols");
        let store = Some(inputs.modules.clone());
        atlas_app::api::App::open(inputs, store, tiny::TINY, "tiny")
            .unwrap_or_else(|e| panic!("{e}"))
    }
}

impl Drop for PrivateProject {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove private fixture");
    }
}

#[test]
fn atlas_fake_answers_the_committed_questions_as_atlas_app_does() {
    let committed = Fake::tiny().recording().clone();
    let q = Questions::of(&committed);
    let mut again = || -> Result<Box<dyn Atlas>, String> { Ok(Box::new(open())) };
    let asked = ask(&q, &mut again).unwrap_or_else(|e| panic!("{e}"));
    let mut fake =
        || -> Result<Box<dyn Atlas>, String> { Ok(Box::new(Fake::new(committed.clone()))) };
    let mut replayed = ask(&q, &mut fake).expect("the fake answers the same questions");
    atlas_fake::replay::ask_recorded_readings(&committed, &mut replayed)
        .expect("the fake answers each reading from its recorded precondition");
    assert!(
        differences(&asked, &replayed).is_empty(),
        "the fake differs from atlas-app: {:?}",
        differences(&asked, &replayed)
    );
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
    let mut perturbed = committed.clone();
    perturbed.commands[0].1 = Ok("perturbed".into());
    let d = differences(&perturbed, &asked);
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].starts_with("commands[0]"), "{d:?}");
    // Controls: each sequence's unsaved state and its refusal without the prerequisite are
    // held to atlas-app too, including the empty answer after adding and removing a page.
    for (edit, _) in &committed.setups {
        let mut perturbed = committed.clone();
        perturbed.unsaved.retain(|(e, _)| e != edit);
        assert!(differences(&perturbed, &asked)
            .iter()
            .any(|d| d.starts_with("unsaved")));
        let mut perturbed = committed.clone();
        perturbed.setup_refusals.retain(|(e, _)| e != edit);
        assert!(differences(&perturbed, &asked)
            .iter()
            .any(|d| d.starts_with("setup_refusals")));
    }
}

#[test]
fn sequence_unsaved_answers_match_atlas_app_across_save() {
    let r = Fake::tiny().recording().clone();
    assert_eq!(r.setups.len(), 2, "SEE ALSO and make/retype are covered");
    let project = PrivateProject::new("sequence-save");
    let root = &project.0;
    let files: Vec<_> = [
        root.join(format!("names/{}.yaml", tiny::TINY)),
        root.join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY)),
    ]
    .into_iter()
    .map(|path| {
        let bytes = std::fs::read(&path).expect("synthetic baseline");
        (path, bytes)
    })
    .collect();
    let apply = |atlas: &mut dyn Atlas, edit: &Edit| {
        atlas
            .command(Command {
                against: atlas.revision(),
                edit: edit.clone(),
            })
            .unwrap_or_else(|e| panic!("{edit:?}: {e}"));
    };
    let left = |atlas: &dyn Atlas| atlas.unsaved(atlas.revision()).expect("unsaved answered");
    for (edit, setup) in &r.setups {
        for save in [false, true] {
            for (path, bytes) in &files {
                std::fs::write(path, bytes).expect("restore synthetic baseline");
            }
            let mut app = project.open();
            let mut fake = Fake::new(r.clone());
            for first in setup {
                apply(&mut app, first);
                apply(&mut fake, first);
            }
            assert_eq!(left(&fake), left(&app));
            if save {
                let save = Edit::Save { confirmed: vec![] };
                apply(&mut app, &save);
                apply(&mut fake, &save);
                assert!(left(&app).is_empty());
                assert_eq!(left(&fake), left(&app));
            }
            apply(&mut app, edit);
            apply(&mut fake, edit);
            let expected = left(&app);
            assert_eq!(left(&fake), expected, "{edit:?}, save={save}");
            // Controls: without Save the removed page cancels its addition and the structure
            // is unsaved; with Save the removal is unsaved and only the local's six parts differ.
            let count = match (edit, save) {
                (Edit::SeeAlso { .. }, false) => 0,
                (Edit::SeeAlso { .. }, true) => 1,
                (Edit::Local(_), false) => 9,
                (Edit::Local(_), true) => 6,
                _ => panic!("unexpected sequence"),
            };
            assert_eq!(expected.edits(), count);
            for next in [Edit::Undo, Edit::Redo, Edit::Discard] {
                apply(&mut app, &next);
                apply(&mut fake, &next);
                assert_eq!(left(&fake), left(&app), "{edit:?}, save={save}, {next:?}");
            }
            if save {
                // Discard retains the saved prerequisite and the next edit uses it again.
                apply(&mut app, edit);
                apply(&mut fake, edit);
                assert_eq!(left(&fake), expected);
                assert_eq!(left(&fake), left(&app));
            }
        }
    }
    for (path, bytes) in files {
        std::fs::write(path, bytes).expect("restore synthetic baseline");
    }
}

#[test]
fn sequence_unsaved_answers_match_atlas_app_across_partial_save() {
    let recording = Fake::tiny().recording().clone();
    let (retype, setup) = recording
        .setups
        .iter()
        .find(|(edit, _)| matches!(edit, Edit::Local(_)))
        .expect("make a structure, then retype a local");
    let name = Edit::FunctionName {
        function: atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_FUNCTION)),
        name: tiny::TINY_FUNCTION.into(),
    };
    let apply = |atlas: &mut dyn Atlas, edit: &Edit| {
        atlas
            .command(Command {
                against: atlas.revision(),
                edit: edit.clone(),
            })
            .unwrap_or_else(|e| panic!("{edit:?}: {e}"));
    };
    let left = |atlas: &dyn Atlas| {
        let mut left = atlas.unsaved(atlas.revision()).expect("unsaved answered");
        left.files.sort_by(|a, b| a.file.cmp(&b.file));
        left
    };
    // Both orders exercise the retained Undo snapshot, including one made before the structure.
    for name_first in [false, true] {
        for save in [false, true] {
            let project = PrivateProject::new("partial-sequence-save");
            let mut app = project.open();
            let mut edits = setup.clone();
            edits.insert(if name_first { 0 } else { edits.len() }, name.clone());
            for edit in &edits {
                apply(&mut app, edit);
            }
            let before = left(&app);
            let mut r = recording.clone();
            let save_edit = Edit::Save { confirmed: vec![] };
            if save {
                apply(&mut app, &save_edit);
                let report = app.history(app.revision()).unwrap().last_save.unwrap();
                assert_eq!(report.refused.len(), 1);
                assert_eq!(report.refused[0].file, "names");
                assert!(report.edits.iter().any(|e| e.saved));
                r.save_refused = report.refused;
            }
            let mut fake = Fake::new(r);
            for edit in &edits {
                apply(&mut fake, edit);
            }
            assert_eq!(left(&fake), before);
            if save {
                apply(&mut fake, &save_edit);
                assert_eq!(fake.history(fake.revision()), app.history(app.revision()));
            }
            assert_eq!(left(&fake), left(&app));
            if save {
                // Undo the refused names edit: the saved structure must survive its snapshot.
                for next in [Edit::Undo, Edit::Redo] {
                    apply(&mut app, &next);
                    apply(&mut fake, &next);
                    assert_eq!(left(&fake), left(&app));
                    assert!(fake.answer(retype).unwrap().is_ok());
                }
            }
            apply(&mut app, retype);
            apply(&mut fake, retype);
            let expected = left(&app);
            assert_eq!(left(&fake), expected);
            // Control: without Save the structure's three parts are still unsaved.
            let annotations = expected
                .files
                .iter()
                .find(|f| f.file == "annotations")
                .unwrap();
            assert_eq!(annotations.parts.len(), if save { 6 } else { 9 });
            for next in [Edit::Undo, Edit::Redo, Edit::Discard] {
                apply(&mut app, &next);
                apply(&mut fake, &next);
                assert_eq!(left(&fake), left(&app));
            }
            // Discard retains only a saved structure; the unsaved control loses the prerequisite.
            assert_eq!(fake.answer(retype).unwrap().is_ok(), save);
            if save {
                apply(&mut app, retype);
                apply(&mut fake, retype);
                assert_eq!(left(&fake), left(&app));
                assert_eq!(left(&fake).edits(), 6);
            } else {
                assert!(app
                    .command(Command {
                        against: app.revision(),
                        edit: retype.clone(),
                    })
                    .is_err());
            }
        }
    }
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
        let f = atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_FUNCTION));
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
    let f = atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_FUNCTION));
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
    let f = atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_FUNCTION));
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
        function: atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_PAGE)),
        ty: "int".into(),
        source: atlas_api::Source::Reading {
            corpus: None,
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
            &atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_PAGE)),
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

/// What is left of a function, as the list says it, by its steps (ATL-55.6).
fn open_steps(
    app: &atlas_app::api::App,
    f: &atlas_api::FunctionId,
) -> Vec<(String, Option<usize>)> {
    app.steps(app.revision(), f)
        .unwrap_or_else(|r| panic!("{r}"))
        .steps
        .into_iter()
        .filter(|s| s.state != atlas_api::StepState::Done)
        .map(|s| (s.kind, s.position))
        .collect()
}

/// ATL-55.6: every row of tiny's queue says what is left of its function by the steps' own path:
/// its `left` is its steps not done, kind, position and state; and an edit leaves the row saying what its steps say after it. The
/// controls: a row's left taken one step from is caught, and some row has something left.
#[test]
fn the_queue_says_what_is_left_of_each_function_by_its_steps() {
    let mut app = open();
    let list = |app: &atlas_app::api::App| {
        app.function_list(app.revision(), &atlas_api::ListQuery::of(tiny::TINY))
            .unwrap_or_else(|r| panic!("{r}"))
    };
    let left_of = |r: &atlas_api::ListRow| -> Vec<(String, Option<usize>)> {
        r.left
            .iter()
            .map(|l| (l.kind.clone(), l.position))
            .collect()
    };
    let l = list(&app);
    let rows: Vec<&atlas_api::ListRow> = l.groups.iter().flat_map(|g| &g.rows).collect();
    assert!(
        rows.iter().any(|r| r.left.len() > 1),
        "nothing is left of any"
    );
    for r in &rows {
        let steps = app.steps(app.revision(), &r.function).expect("its steps");
        let states: Vec<atlas_api::StepState> = steps
            .steps
            .iter()
            .filter(|s| s.state != atlas_api::StepState::Done)
            .map(|s| s.state)
            .collect();
        assert_eq!(open_steps(&app, &r.function), left_of(r), "{}", r.name);
        let said: Vec<atlas_api::StepState> = r.left.iter().map(|l| l.state).collect();
        assert_eq!(states, said, "{}", r.name);
    }
    // Control: a row's left one step short is not its steps.
    let short = rows.iter().find(|r| r.left.len() > 1).expect("a row");
    let mut cut = left_of(short);
    cut.pop();
    assert_ne!(open_steps(&app, &short.function), cut);
    // An edit: a function named by its name step's proposal; its row says what its steps say
    // after it, and the name is no longer left.
    let (unnamed, edit) = rows
        .iter()
        .find_map(|r| {
            let steps = app.steps(app.revision(), &r.function).ok()?;
            let take = steps
                .steps
                .iter()
                .find(|s| s.kind == "name" && s.state != atlas_api::StepState::Done)?
                .take
                .clone()?;
            Some((r.function.clone(), take.edit))
        })
        .expect("a function its name step proposes a name for");
    let against = app.revision();
    app.command(Command { against, edit })
        .unwrap_or_else(|r| panic!("{r}"));
    let after = list(&app);
    let row = after
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .find(|r| r.function == unnamed)
        .expect("still listed");
    assert_eq!(open_steps(&app, &unnamed), left_of(row));
    assert!(
        !row.left.iter().any(|l| l.kind == "name"),
        "the name is still left"
    );
}

/// A local decomp keeps in its temporary space (sceTinyPassesField's `mode`, `print
/// map`'s `u`) is said to be one, and its menu lists Customize with why it cannot be chosen, and
/// Copy. The control: the register locals of the same function keep their full menu.
#[test]
fn a_local_decomp_keeps_in_a_temporary_is_said_to_be_one_and_is_not_named() {
    use atlas_api::{Action, TokenAt};
    let app = open();
    let at = app.revision();
    let f = atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_LAYOUT_FUNCTION));
    let c = app.function_c(at, &f).expect("the C");
    let tokens = |name: &str| -> Vec<(usize, usize, Option<Subject>)> {
        c.lines
            .iter()
            .enumerate()
            .flat_map(|(i, l)| {
                l.tokens
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.text == name)
                    .map(move |(j, t)| (i, j, t.subject.clone()))
            })
            .collect()
    };
    let menu = |(line, token): (usize, usize)| {
        app.token_menu(
            at,
            &TokenAt {
                function: f.clone(),
                line,
                token,
            },
        )
        .expect("a menu")
    };
    let temporary = tokens("mode");
    assert!(temporary.len() > 1, "{temporary:?}");
    for (line, token, subject) in &temporary {
        assert_eq!(Some(Subject::Temporary), *subject);
        let m = menu((*line, *token));
        assert_eq!("mode · a local decomp keeps in a temporary", m.head);
        let actions: Vec<Action> = m.items.iter().map(|i| i.action).collect();
        assert_eq!(vec![Action::Customize, Action::Copy], actions);
        assert_eq!(
            Some(atlas_app::workbench::TEMPORARY_WHY),
            m.items[0].disabled.as_deref()
        );
        assert_eq!(None, m.items[1].disabled);
    }
    // The control: a register local beside it is a local, its Customize offered.
    let register = tokens("iVar1");
    assert!(!register.is_empty());
    for (line, token, subject) in register {
        assert!(
            matches!(subject, Some(Subject::Local { .. })),
            "{subject:?}"
        );
        let m = menu((line, token));
        assert!(m.head.starts_with("iVar1 · a local, "), "{}", m.head);
        let customize = m
            .items
            .iter()
            .find(|i| i.action == Action::Customize)
            .expect("Customize");
        assert_eq!(None, customize.disabled);
        assert!(m.items.iter().any(|i| i.action == Action::Uses));
    }
}

/// atl-107.1: the person's command gate writes model sources to both files and reads them back.
#[test]
fn model_reading_uses_the_edit_gate_and_survives_save_and_reopen() {
    use atlas_api::{By, FormFor, FunctionId, Origin, Source};
    let project = PrivateProject::new("model-reading");
    let mut app = project.open();
    let function = FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_PAGE));
    let model_reading = |function: &FunctionId| {
        let listing = app.listing(app.revision(), function).unwrap();
        let line = listing
            .lines
            .iter()
            .find(|line| line.address.is_some())
            .unwrap();
        Source::ModelReading {
            model: "example/model".into(),
            image: listing.image.unwrap(),
            at: format!("{:#x}", line.address.unwrap()),
            insn: line.line.tokens[1..line.note_at.unwrap_or(line.line.tokens.len())]
                .iter()
                .map(|t| t.text.as_str())
                .collect(),
        }
    };
    let source = model_reading(&function);
    let doc = |source| Edit::Doc {
        function: function.clone(),
        param: None,
        text: "A model's description.".into(),
        source,
        also: vec![],
    };
    let local = customize(&app, "model_local");
    let local_source = model_reading(&local.local.function);
    // Controls: each incomplete source is refused atomically in names/ and annotations/.
    for key in ["model", "image", "at", "insn"] {
        for value in ["", "  "] {
            let mut pick = source.pick();
            pick.insert(key.into(), value.into());
            let broken = Source::from_pick(&pick).unwrap();
            let mut broken_local = local.clone();
            broken_local.source = broken.clone();
            for edit in [doc(broken), Edit::Local(broken_local)] {
                let before = app.revision();
                assert!(
                    app.command(Command {
                        against: before,
                        edit
                    })
                    .is_err(),
                    "{key}"
                );
                assert_eq!(app.revision(), before);
                assert!(app.unsaved(before).unwrap().is_empty());
            }
        }
    }
    app.command(Command {
        against: app.revision(),
        edit: doc(source.clone()),
    })
    .unwrap();
    app.command(Command {
        against: app.revision(),
        edit: Edit::Returns {
            function: function.clone(),
            ty: "int32_t".into(),
            source: source.clone(),
            also: vec![],
        },
    })
    .unwrap();
    let mut named = local.clone();
    named.source = local_source.clone();
    app.command(Command {
        against: app.revision(),
        edit: Edit::Local(named),
    })
    .unwrap();
    app.command(Command {
        against: app.revision(),
        edit: Edit::Save { confirmed: vec![] },
    })
    .unwrap();
    assert!(app.unsaved(app.revision()).unwrap().is_empty());
    drop(app);
    let app = project.open();
    for of in [
        FormFor::Part {
            function: function.clone(),
            part: "doc".into(),
        },
        FormFor::Local {
            local: local.local.clone(),
            part: atlas_api::Part::Name,
        },
    ] {
        let form = app.source_form(app.revision(), &of).unwrap();
        let stored = form
            .reuse
            .iter()
            .find(|r| r.pick.get("model") == Some(&"example/model".to_string()))
            .expect("model source reloaded");
        let expected = if matches!(of, FormFor::Local { .. }) {
            &local_source
        } else {
            &source
        };
        assert_eq!(&Source::from_pick(&stored.pick).unwrap(), expected);
    }
    let header = app.header(app.revision(), tiny::TINY).unwrap();
    let evidence: Vec<_> = header
        .declarations
        .iter()
        .flat_map(|d| d.evidence.iter())
        .collect();
    assert!(evidence.iter().any(|e| e.origin == Origin::Model && matches!(&e.source, Some(By::ModelReading { model, insn, .. }) if model == "example/model" && !insn.is_empty())));
    // Control: the same query before the edit has no model evidence.
    let untouched = open();
    assert!(!untouched
        .header(untouched.revision(), tiny::TINY)
        .unwrap()
        .declarations
        .iter()
        .flat_map(|d| d.evidence.iter())
        .any(|e| e.origin == Origin::Model));
}

#[test]
fn seeded_tiny_readings_hold_to_the_built_image() {
    let root = scratch();
    let repo = root.join(tiny::REPO);
    let measured =
        atlas_format::layout::read_library(&repo.join(format!("measured/ps4/{}", tiny::TINY)))
            .unwrap();
    for (path, annotations) in [
        (format!("names/{}.yaml", tiny::TINY), false),
        (format!("annotations/ps4/11.00/{}.yaml", tiny::TINY), true),
    ] {
        let text = std::fs::read_to_string(repo.join(path)).unwrap();
        let doc = if annotations {
            atlas_choices::annotations::read(&text).unwrap()
        } else {
            atlas_choices::names::read(&text).unwrap()
        };
        let check = |doc: &serde_json::Map<String, serde_json::Value>| {
            atlas_app::reading::faults(doc, &[&measured], Some(&root.join("store")))
        };
        let (faults, pending) = check(&doc);
        // Its one value is a person's, whose number no check verifies.
        let codes: Vec<_> = pending.iter().map(|f| f.code).collect();
        let values: &[&str] = if annotations {
            &[]
        } else {
            &["number-not-shown"]
        };
        assert_eq!(codes, values, "{pending:?}");
        assert!(faults.is_empty(), "{faults:?}");
        // Control: move one seeded reading outside the image, retaining its kind and image.
        let mut broken = serde_json::Value::Object(doc);
        let source = if annotations {
            &mut broken["locals"][0]["sources"][0]
        } else {
            &mut broken["functions"][0]["params"][0]["sources"][0]
        };
        assert_eq!(source["kind"], "reading");
        source["at"] = serde_json::json!("0xffffffffffffffff");
        let (faults, pending) = check(broken.as_object().unwrap());
        let codes: Vec<_> = pending.iter().map(|f| f.code).collect();
        assert_eq!(codes, values, "{pending:?}");
        assert!(
            faults.iter().any(|f| f.code == "address-not-instruction"),
            "{faults:?}: {broken}"
        );
    }
}

#[test]
fn public_structure_readings_accept_data_bytes_and_refuse_instruction_interiors() {
    let root = scratch();
    let measured = atlas_format::layout::read_library(
        &root
            .join(tiny::REPO)
            .join(format!("measured/ps4/{}", tiny::TINY)),
    )
    .unwrap();
    let image = root.join("store/ps4/firmware/11.00").join(
        measured["image"]["source_path"]
            .as_str()
            .unwrap()
            .trim_start_matches('/'),
    );
    let image = atlas_image::image::Image::read(std::fs::read(image).unwrap()).unwrap();
    let data = image
        .module()
        .segments
        .iter()
        .find(|s| !s.executable && s.memsz > 0)
        .unwrap()
        .vaddr;
    let lines = atlas_decomp::listing::list_export(
        &image,
        &atlas_shared::nid("sceTinyTakesPath"),
        &Default::default(),
    )
    .unwrap();
    let starts: Vec<_> = lines.iter().filter_map(|line| line.address).collect();
    let pair = starts.windows(2).find(|p| p[1] > p[0] + 1).unwrap();
    for (address, accepted) in [
        (data, true),
        (pair[0] + 1, false),
        (pair[0], true),
        (u64::MAX, false),
        (data, true),
    ] {
        let mut app = open();
        let before = app.revision();
        let layout = app.layouts(before, tiny::TINY).unwrap().rows[0].key.clone();
        let source = atlas_api::Source::Reading {
            corpus: None,
            image: "libSceTiny.sprx".into(),
            at: format!("{address:#x}"),
        };
        for of in [
            atlas_api::FormFor::Structure {
                layout: layout.clone(),
            },
            atlas_api::FormFor::Field {
                layout: layout.clone(),
                index: 0,
                part: atlas_api::Part::Name,
            },
        ] {
            let checked = app
                .check_source(
                    before,
                    &atlas_api::CheckAsk {
                        of,
                        pick: source.pick(),
                        also: vec![],
                    },
                )
                .unwrap();
            assert_eq!(
                checked.refused.is_none(),
                accepted,
                "{address:#x}: {checked:?}"
            );
        }
        let result = app.command(Command {
            against: before,
            edit: Edit::Structure {
                layout,
                name: "SyntheticShape".into(),
                source,
            },
        });
        assert_eq!(result.is_ok(), accepted, "{address:#x}: {result:?}");
        if !accepted {
            assert_eq!(
                app.revision(),
                before,
                "a refused source leaves nothing edited"
            );
            assert!(app.unsaved(before).unwrap().is_empty());
        }
    }
}

/// The image resolver must retain every recorded base read panel. Keep this query-only
/// check separate from the comprehensive command replay; stale revisions are its controls.
#[test]
fn base_function_read_panels_match_recordings_with_stale_controls() {
    let fake = Fake::tiny();
    let q = Questions::of(fake.recording());
    let app = open();
    let at = app.revision();
    let stale = Revision(at.0 + 1);
    macro_rules! panels {
        ($field:ident, $method:ident) => {{
            let mut successful = 0;
            for key in &q.$field {
                let expected = fake.$method(at, key);
                assert_eq!(app.$method(at, key), expected, "{}: {key:?}", stringify!($method));
                if expected.is_ok() {
                    successful += 1;
                    assert!(matches!(app.$method(stale, key), Err(Refusal::Stale { now }) if now == at));
                }
            }
            assert!(successful > 0, "{} needs a recorded success control", stringify!($method));
        }};
    }
    panels!(c, function_c);
    panels!(cards, call_card);
    panels!(listings, listing);
    panels!(listing_cards, listing_card);
    panels!(summaries, summary);
    panels!(types, type_card);
    panels!(call_sites, call_sites);
    panels!(readings, reading);
}

#[test]
fn unresolved_call_cards_keep_facts_with_resolved_import_control() {
    use atlas_api::{CallAt, Followed, FunctionId, View};
    let app = open();
    let at = app.revision();
    for (name, caller, resolved) in [
        (
            "sceTinyLogf",
            FunctionId::base(tiny::TINY, atlas_shared::nid("sceTinyPassesField")),
            false,
        ),
        (
            "sceTinyTakesPath",
            FunctionId::base(tiny::TINY_CALLER, atlas_shared::nid("sceTinyCallerTwo")),
            true,
        ),
    ] {
        let c = app.function_c(at, &caller).unwrap();
        let listing = app.listing(at, &caller).unwrap();
        for (view, lines) in [
            (View::C, c.lines),
            (
                View::Listing,
                listing.lines.into_iter().map(|l| l.line).collect(),
            ),
        ] {
            let (line, call) = lines
                .iter()
                .enumerate()
                .find_map(|(line, l)| {
                    l.calls
                        .iter()
                        .position(|c| {
                            if resolved {
                                c.target.as_ref().is_some_and(|id| {
                                    id.library == tiny::TINY
                                        && id.function == atlas_shared::nid(name)
                                })
                            } else {
                                c.name == name
                            }
                        })
                        .map(|call| (line, call))
                })
                .unwrap_or_else(|| {
                    panic!(
                        "fixture call {name} in {view:?}: {:?}",
                        lines.iter().flat_map(|l| &l.calls).collect::<Vec<_>>()
                    )
                });
            let call = CallAt {
                function: caller.clone(),
                line,
                call,
            };
            let card = match view {
                View::C => app.call_card(at, &call),
                View::Listing => app.listing_card(at, &call),
            }
            .expect("informational card even without navigation");
            assert_eq!(card.name, name);
            assert!(!card.state.is_empty());
            assert!(!card.from.is_empty());
            assert!(card.said.is_some());
            assert_eq!(card.callee.is_some(), resolved);
            assert_eq!(card.followable, resolved);
            let token = lines[line].tokens.iter().position(|t| matches!(t.subject, Some(Subject::Call { call: index }) if index == call.call)).expect("call token");
            let token = atlas_api::TokenAt {
                function: caller.clone(),
                line,
                token,
            };
            let menu = match view {
                View::C => app.token_menu(at, &token),
                View::Listing => app.listing_menu(at, &token),
            }
            .unwrap();
            let follow = menu
                .items
                .iter()
                .find(|item| item.action == atlas_api::Action::Follow)
                .expect("Follow item");
            assert_eq!(follow.disabled.is_none(), resolved);
            if !resolved {
                assert_eq!(follow.disabled.as_deref(), Some(card.follow.as_str()));
            }
            let followed = app.follow(at, view, &call);
            if resolved {
                let Followed::Place { function, .. } = followed.unwrap() else {
                    panic!("function destination")
                };
                assert_eq!(card.callee, Some(function));
            } else {
                if view == View::C {
                    assert!(!lines[line].calls[call.call]
                        .said
                        .as_ref()
                        .unwrap()
                        .words
                        .contains("code unavailable:"));
                } else {
                    assert!(!app.listing(at, &caller).unwrap().lines[line]
                        .notes
                        .iter()
                        .any(|note| note.contains("code unavailable:")));
                }
                assert_eq!(card.state, "not measured");
                assert_eq!(card.from, "Ghidra's guess (ABI-131)");
                assert_eq!(
                    card.signature, None,
                    "no prototype guessed for an unresolved import"
                );
                assert_eq!(card.follow, "the import sceTinyLogf names no library");
                assert!(followed.is_err(), "no made-up function to follow");
                let wire = serde_json::to_value(&card).unwrap();
                assert!(wire.get("callee").is_none());
                assert_eq!(
                    serde_json::from_value::<atlas_api::CallCard>(wire).unwrap(),
                    card
                );
            }
        }
    }
}

#[test]
fn guide_corpus_object_access_has_no_function_availability_note_with_function_control() {
    use atlas_api::{CorpusImage, FunctionId};
    let app = open();
    let at = app.revision();
    let sites = app
        .call_sites(
            at,
            &FunctionId::base(tiny::TINY, atlas_shared::nid("sceTinyTakesPath")),
        )
        .unwrap();
    let caller = sites
        .groups
        .iter()
        .flat_map(|g| &g.sites)
        .filter_map(|s| s.opens.as_ref())
        .find(|f| CorpusImage::of(&f.library).is_some() && f.function == "fn_0")
        .expect("guide corpus caller");
    let listing = app.listing(at, caller).unwrap();
    let object = listing
        .lines
        .iter()
        .find(|line| {
            line.line
                .calls
                .iter()
                .any(|c| c.name == atlas_shared::nid("gTinyExternal"))
        })
        .expect("synthetic object access");
    assert!(object.line.calls.iter().all(|c| c.target.is_none()));
    assert!(
        object.notes.is_empty(),
        "an object is not unavailable function code: {object:?}"
    );
    // Control: the function call on the same listing keeps a real destination.
    assert!(listing.lines.iter().flat_map(|l| &l.line.calls).any(|c| c
        .target
        .as_ref()
        .is_some_and(|id| id.function == atlas_shared::nid("sceTinyTakesPath"))));
}
