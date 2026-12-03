//! ATL-2.1: commands from atlas-ui, over atlas-fake's recorded answers, by accessibility label.
//! Customize variable's Apply writes and closes; a refusal stays in the form under its field; a
//! command made against a revision gone is refused as Stale and the form is read again. Every check
//! is paired with a control.

mod support;

use atlas_api::{Command, CustomizeLocal, Edit, Refusal, Subject, TokenAt};
use atlas_ui::AtlasUi;
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness, has, right_click, shot};

/// A local of the recording with a recorded answer to Customize variable: the first drawn with
/// `pick(answer)` and the source its form offers, its token's text and the edit recorded.
fn recorded_local(
    app: &AtlasUi,
    pick: impl Fn(&Result<String, Refusal>) -> bool,
    rename_only: bool,
) -> (String, CustomizeLocal, Result<String, Refusal>) {
    let fake = support::fake();
    let rev = app.atlas.revision();
    let f = app.sel.function.clone().expect("a function is selected");
    let c = app.atlas.function_c(rev, &f).expect("the C is recorded");
    for line in &c.lines {
        for t in &line.tokens {
            let Some(Subject::Local { storage }) = &t.subject else {
                continue;
            };
            for (edit, answer) in &fake.recording().commands {
                let Edit::Local(e) = edit else { continue };
                if e.local.function != f || e.local.storage != *storage || !pick(answer) {
                    continue;
                }
                let form = app
                    .atlas
                    .customize_form(rev, &e.local)
                    .expect("a local's form");
                let unchanged = form.ty == e.ty && form.array == e.array;
                if rename_only == unchanged && e.source == form.source.pick {
                    return (t.text.clone(), e.clone(), answer.clone());
                }
            }
        }
    }
    panic!("the recording answers no Customize variable of a local drawn as asked")
}

/// A model's successful rename is not the rename a person submits with the offered source.
/// This selection check runs without a GPU; the harness tests below exercise the dialog.
#[test]
fn recorded_local_matches_the_forms_source_with_model_commands_present() {
    let mut app = support::app();
    let (_, edit, answer) = recorded_local(&app, Result::is_ok, true);
    let form = app
        .atlas
        .customize_form(app.atlas.revision(), &edit.local)
        .unwrap();
    assert_eq!(edit.source, form.source.pick);

    // Control: the same local also has a successful command with model provenance.
    let fake = support::fake();
    let model = fake
        .recording()
        .commands
        .iter()
        .find_map(|(e, a)| match e {
            Edit::Local(e)
                if e.local == edit.local
                    && a.is_ok()
                    && matches!(e.source, atlas_api::Source::ModelReading { .. }) =>
            {
                Some(e)
            }
            _ => None,
        })
        .expect("a successful model-sourced rename of the same local");
    assert_ne!(edit.source, model.source);
    let mut with_offered_source = model.clone();
    with_offered_source.source = form.source.pick;
    assert!(fake.answer(&Edit::Local(with_offered_source)).is_none());

    let applied = app
        .atlas
        .command(Command {
            against: app.atlas.revision(),
            edit: Edit::Local(edit),
        })
        .expect("the selected rename is recorded with the source the form submits");
    assert_eq!(applied.message, answer.unwrap());
}

/// Customize variable opened on the first token drawn as `local`.
fn open_customize(h: &mut Harness<'_, AtlasUi>, local: &str) {
    right_click(h, local);
    h.get_by_role_and_label(Role::Button, "Rename or retype…")
        .click();
    h.run_steps(2);
    assert!(h.state().code.customize_open(), "the dialog did not open");
}

/// The name field emptied and `name` typed, as a person does it.
fn type_name(h: &mut Harness<'_, AtlasUi>, name: &str) {
    support::input(h, "name").click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    support::input(h, "name").type_text(name);
    h.run_steps(2);
}

fn apply(h: &mut Harness<'_, AtlasUi>) {
    h.get_by_role_and_label(Role::Button, "Apply").click();
    h.run_steps(3);
}

#[test]
fn apply_in_customize_variable_writes_and_closes() {
    let mut h = harness();
    let (local, edit, answer) = recorded_local(h.state(), Result::is_ok, true);
    let before = h.state().atlas.revision();
    open_customize(&mut h, &local);
    type_name(&mut h, &edit.name);
    apply(&mut h);
    assert!(
        !h.state().code.customize_open(),
        "Apply left the dialog open"
    );
    assert_eq!(h.state().atlas.revision().0, before.0 + 1);
    // The C is read again at the new revision: the local is drawn by its new name.
    assert!(has(&h, &edit.name), "the C does not show {:?}", edit.name);
    assert!(!has(&h, &local), "the C still shows {local:?}");
    // ATL-55.3: what it did is said in the confirmation strip, in plain words, never the status bar.
    let said = atlas_ui::words::applied(&Edit::Local(edit.clone()), &answer.unwrap_or_default());
    assert_eq!(support::confirmed(&h).as_deref(), Some(said.as_str()));
    assert_eq!(h.state().status, None);
    shot(&mut h, "applied");
}

#[test]
fn control_a_refused_apply_stays_open_with_the_refusal_under_its_field() {
    let mut h = harness();
    let (local, edit, answer) = recorded_local(
        h.state(),
        |a| matches!(a, Err(Refusal::Refused { field: Some(f), .. }) if f == "name"),
        true,
    );
    let Err(Refusal::Refused { why, .. }) = answer else {
        unreachable!()
    };
    let before = h.state().atlas.revision();
    open_customize(&mut h, &local);
    type_name(&mut h, &edit.name);
    apply(&mut h);
    assert!(
        h.state().code.customize_open(),
        "a refusal closed the dialog"
    );
    let why = atlas_ui::words::plain(&why);
    assert!(has(&h, &why), "the refusal is not shown");
    // Under the name: below the name field and above the type's.
    let refusal = h.get_by_label(&why).rect();
    let name = support::input(&h, "name").rect();
    let ty = support::input(&h, "type").rect();
    assert!(
        refusal.top() >= name.bottom() && refusal.bottom() <= ty.top(),
        "the refusal is not under the name field"
    );
    assert_eq!(h.state().atlas.revision(), before);
    shot(&mut h, "refused");
}

#[test]
fn an_apply_against_a_revision_gone_is_stale_and_the_form_is_read_again() {
    let mut h = harness();
    let (local, edit, _) = recorded_local(h.state(), Result::is_ok, true);
    open_customize(&mut h, &local);
    type_name(&mut h, &edit.name);
    // Another edit lands while the dialog is open: the arity, as recorded.
    let other = support::fake()
        .recording()
        .commands
        .iter()
        .find(|(e, a)| matches!(e, Edit::Arity { .. }) && a.is_ok())
        .map(|(e, _)| e.clone())
        .expect("an arity is recorded");
    let rev = h.state().atlas.revision();
    let now = h
        .state_mut()
        .atlas
        .command(Command {
            against: rev,
            edit: other,
        })
        .expect("applied")
        .revision;
    apply(&mut h);
    assert!(
        h.state().code.customize_open(),
        "a stale Apply closed the dialog"
    );
    let stale = atlas_ui::words::refusal(&Refusal::Stale { now });
    assert!(has(&h, &stale), "the dialog does not say it is stale");
    // Read again at the revision now: the same Apply goes through, with what was typed kept.
    assert_eq!(
        support::input(&h, "name").value().as_deref(),
        Some(edit.name.as_str())
    );
    apply(&mut h);
    assert!(!h.state().code.customize_open());
    assert_eq!(h.state().atlas.revision().0, now.0 + 1);
}

#[test]
fn control_escape_in_customize_variable_writes_nothing() {
    let mut h = harness();
    let (local, edit, _) = recorded_local(h.state(), Result::is_ok, true);
    let before = h.state().atlas.revision();
    open_customize(&mut h, &local);
    type_name(&mut h, &edit.name);
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(!h.state().code.customize_open());
    assert_eq!(h.state().atlas.revision(), before);
    assert!(has(&h, &local));
}

#[test]
fn an_applied_rename_names_every_token_of_the_local_and_no_other() {
    // The selection's tokens stay addressed by identity after an edit: a token of the local keeps
    // its storage, whatever its text becomes.
    let fake = support::fake();
    let function = fake
        .recording()
        .c
        .iter()
        .find(|c| c.name == "sceTinyErrnoWrapper")
        .expect("tiny records a function with several locals")
        .function
        .clone();
    let mut app = support::app();
    app.sel.function = Some(function.clone());
    let mut h = support::harness_of(app);
    let (local, edit, _) = recorded_local(h.state(), Result::is_ok, true);
    let before = h
        .state()
        .atlas
        .function_c(h.state().atlas.revision(), &function)
        .expect("the C");
    let mut untouched = Vec::new();
    for (i, line) in before.lines.iter().enumerate() {
        for (j, token) in line.tokens.iter().enumerate() {
            if matches!(&token.subject, Some(Subject::Local { storage }) if *storage != edit.local.storage)
            {
                untouched.push((i, j, token.text.clone()));
            }
        }
    }
    assert!(!untouched.is_empty(), "the control needs another local");
    open_customize(&mut h, &local);
    type_name(&mut h, &edit.name);
    apply(&mut h);
    let app = h.state();
    let rev = app.atlas.revision();
    let f = app.sel.function.clone().expect("selected");
    let c = app.atlas.function_c(rev, &f).expect("the C");
    let mut renamed = Vec::new();
    for (i, l) in c.lines.iter().enumerate() {
        for (j, t) in l.tokens.iter().enumerate() {
            if matches!(&t.subject, Some(Subject::Local { storage }) if *storage == edit.local.storage)
            {
                renamed.push(TokenAt {
                    function: f.clone(),
                    line: i,
                    token: j,
                });
            }
        }
    }
    assert!(!renamed.is_empty());
    for at in &renamed {
        assert_eq!(c.lines[at.line].tokens[at.token].text, edit.name);
    }
    // Control: no token of another storage took the name.
    let others = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter(|t| t.text == edit.name)
        .count();
    assert_eq!(others, renamed.len());
    let unchanged = |c: &atlas_api::FunctionC| {
        untouched.iter().all(|(i, j, text)| {
            c.lines[*i].tokens[*j].text == *text && c.lines[*i].tokens[*j].text != edit.name
        })
    };
    assert!(unchanged(&c), "another local was renamed");
    // Control: the same check catches a rename leaking into an untouched local.
    let mut leaked = c.clone();
    let (i, j, _) = &untouched[0];
    leaked.lines[*i].tokens[*j].text.clone_from(&edit.name);
    assert!(!unchanged(&leaked));
}
