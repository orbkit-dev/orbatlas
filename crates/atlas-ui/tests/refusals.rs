//! ATL-55.3: every refusal is drawn next to the control that caused it (docs/ui/redesign.md rule 5),
//! in plain words, and the status bar is not used for refusals. These are the sites ATL-55.1's
//! inventory found refused only in the status bar: a token menu's Take, a call followed, a job of
//! no form (the digest note's Regenerate) and an argument's dialog of the constants. (A command of
//! the shell refused is held in shell.rs; a library that does not open, in project.rs; a refused
//! edit beside its checkbox, in confirmation.rs; a field's refusal under it, in commands.rs and
//! function.rs.) Over tiny's recording, each planted refusal with its control: the same click
//! with its answer recorded refuses nothing.

mod support;

use atlas_api::{Action, FunctionId, MenuItem, Refusal, Subject, TokenAt, View};
use atlas_fake::{Fake, Recording};
use atlas_ui::blocks::refused;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

type H = Harness<'static, AtlasUi>;

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

fn window(r: Recording, tabs: Vec<Tab>, function: Option<FunctionId>) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    for t in tabs.iter().rev() {
        app.show_tab(*t);
    }
    if let Some(f) = function {
        app.sel.function = Some(f);
    }
    let mut h = support::harness_sized(app, (1440.0, 1600.0));
    h.run_steps(4);
    h
}

/// The token's menu opened, as Enter opens it on the token selected.
fn menu_of(h: &mut H, at: &TokenAt) {
    h.state_mut().sel.token = Some(at.clone());
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(5);
    assert!(h.state().code.menu_open(), "no menu");
}

fn item(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no item {label:?}"))
        .click();
    h.run_steps(4);
}

/// The rect of the first token of the C labelled `text`, in the code view.
fn token_rect(h: &H, text: &str) -> egui::Rect {
    let code = h.state().tab_rect(Tab::Code).expect("the C's tab");
    h.query_all_by_label(text)
        .find(|n| code.contains_rect(n.rect()))
        .unwrap_or_else(|| panic!("no token {text:?} drawn"))
        .rect()
}

/// The refusal block drawn whose words are `why`.
fn refusal_rect(h: &H, why: &str) -> Option<egui::Rect> {
    h.query_all_by_label(&refused::label(why))
        .next()
        .map(|n| n.rect())
}

/// Under `cause`, just below it and starting near its left edge.
fn under(refusal: egui::Rect, cause: egui::Rect) -> bool {
    refusal.top() >= cause.bottom() - 1.0
        && refusal.top() - cause.bottom() < 48.0
        && (refusal.left() - cause.left()).abs() < 24.0
}

/// A Take of a token's menu tiny records applied: the token, its text and the item.
fn a_take(r: &Recording) -> (TokenAt, String, MenuItem) {
    for (at, menu) in &r.menus {
        let Ok(menu) = menu else { continue };
        let Some(item) = menu
            .items
            .iter()
            .find(|i| i.action == Action::Take && i.edit.is_some())
        else {
            continue;
        };
        let edit = item.edit.as_ref().expect("its edit");
        if !r.commands.iter().any(|(e, a)| e == edit && a.is_ok()) {
            continue;
        }
        let Some(c) = r.c.iter().find(|c| c.function == at.function) else {
            continue;
        };
        let text = c.lines[at.line].tokens[at.token].text.clone();
        return (at.clone(), text, item.clone());
    }
    panic!("tiny records no Take applied")
}

#[test]
fn a_take_refused_is_said_under_its_token_and_changes_nothing() {
    let r = tiny();
    let (at, text, take) = a_take(&r);
    let label = atlas_ui::words::menu_item(take.action, &take.label);
    let why = "planted by the test: the name is taken already";
    let mut planted = r.clone();
    for (e, a) in &mut planted.commands {
        if Some(&*e) == take.edit.as_ref() {
            *a = Err(Refusal::Refused {
                field: None,
                why: why.into(),
            });
        }
    }
    let mut h = window(planted, vec![Tab::Code], Some(at.function.clone()));
    let before = h.state().atlas.revision();
    menu_of(&mut h, &at);
    item(&mut h, &label);
    assert_eq!(
        h.state().atlas.revision(),
        before,
        "a refused Take changed something"
    );
    let refusal = refusal_rect(&h, why).expect("the refusal is not drawn");
    assert!(
        under(refusal, token_rect(&h, &text)),
        "the refusal {refusal:?} is not under its token"
    );
    assert!(support::has(&h, atlas_ui::words::NOTHING_CHANGED));
    assert_eq!(h.state().status, None, "the status bar said it");
    assert_eq!(h.state().confirmation, None);
    // Gone with a press anywhere, as a menu is.
    support::press_at(&mut h, egui::pos2(700.0, 1500.0));
    h.run_steps(2);
    assert_eq!(
        refusal_rect(&h, why),
        None,
        "the refusal stays after a press"
    );

    // Control: the Take recorded applied refuses nothing and is said in the strip.
    let mut h = window(r, vec![Tab::Code], Some(at.function.clone()));
    menu_of(&mut h, &at);
    item(&mut h, &label);
    assert_eq!(h.state().atlas.revision().0, before.0 + 1);
    assert!(h.state().code.refusal.is_none());
    assert!(h.state().confirmation.is_some());
}

/// A call of tiny's C whose following is recorded: its token and its text.
fn a_follow(r: &Recording) -> (TokenAt, String) {
    for ((view, call), answer) in &r.code_views.follows {
        if *view != View::C || answer.is_err() {
            continue;
        }
        let Some(c) = r.c.iter().find(|c| c.function == call.function) else {
            continue;
        };
        let line = &c.lines[call.line];
        let Some(j) = line
            .tokens
            .iter()
            .position(|t| matches!(t.subject, Some(Subject::Call { call: k }) if k == call.call))
        else {
            continue;
        };
        let at = TokenAt {
            function: call.function.clone(),
            line: call.line,
            token: j,
        };
        return (at, line.tokens[j].text.clone());
    }
    panic!("tiny records no call followed")
}

#[test]
fn a_call_that_cannot_be_followed_is_said_under_it() {
    let r = tiny();
    let (at, text) = a_follow(&r);
    let mut planted = r.clone();
    planted.code_views.follows.retain(|((v, call), _)| {
        !(*v == View::C && call.function == at.function && call.line == at.line)
    });
    let mut h = window(planted, vec![Tab::Code], Some(at.function.clone()));
    menu_of(&mut h, &at);
    item(&mut h, "Follow it");
    assert_eq!(
        h.state().sel.function.as_ref(),
        Some(&at.function),
        "it moved"
    );
    let why = h
        .state()
        .code
        .refusal
        .clone()
        .expect("the refusal is kept beside the call")
        .why;
    assert!(why.contains("was not recorded"), "{why}");
    let refusal = refusal_rect(&h, &why).expect("the refusal is not drawn");
    assert!(under(refusal, token_rect(&h, &text)), "not under its call");
    assert_eq!(h.state().status, None, "the status bar said it");

    // Control: recorded, the call is followed and nothing is refused.
    let mut h = window(r, vec![Tab::Code], Some(at.function.clone()));
    menu_of(&mut h, &at);
    item(&mut h, "Follow it");
    assert!(h.state().code.refusal.is_none());
}

/// tiny's project with a note whose Regenerate button the recording has no answer for.
fn noted(record_the_job: bool) -> Recording {
    let mut r = tiny();
    let p = r.project.as_mut().expect("tiny's project");
    p.notes = vec!["the measuring digest moved: measured/ is from another orbatlas".into()];
    p.actions = vec![atlas_api::NoteAction {
        note: 0,
        title: "Regenerate".into(),
        job: atlas_api::Job::Regenerate,
    }];
    // The stale project's jobs (tiny's own records none of the digest's), its Regenerate among
    // them, or taken away.
    r.jobs = Fake::stale().recording().jobs.clone();
    if !record_the_job {
        r.jobs.retain(|(j, _)| *j != atlas_api::Job::Regenerate);
    }
    r
}

#[test]
fn a_job_of_no_form_refused_is_said_beside_its_button() {
    // ATL-55.11: no notes bar; the note's job is in Project's card.
    let mut h = window(noted(false), vec![Tab::Project], None);
    let regenerate = atlas_ui::words::REGENERATE;
    let button = h.get_by_role_and_label(Role::Button, regenerate).rect();
    h.get_by_role_and_label(Role::Button, regenerate).click();
    h.run_steps(4);
    let (_, why) = h.state().jobs.refused.clone().expect("the refusal is kept");
    assert!(why.contains("not recorded"), "{why}");
    // In Project the job's card is its row: the refusal is its text, beside its button.
    let refusal = h
        .query_all_by_label_contains(&atlas_ui::words::plain(&why))
        .next()
        .map(|n| n.rect())
        .expect("the refusal is not drawn");
    assert!(
        (refusal.center().y - button.center().y).abs() < 120.0,
        "the refusal {refusal:?} is not beside its button {button:?}"
    );
    assert_eq!(h.state().status, None, "the status bar said it");
    // Control: recorded, it starts and nothing is refused.
    let mut h = window(noted(true), vec![Tab::Project], None);
    h.get_by_role_and_label(Role::Button, atlas_ui::words::REGENERATE)
        .click();
    h.run_steps(4);
    assert!(h.state().jobs.refused.is_none());
    assert!(h.state().jobs.progress().is_some(), "the job did not start");
}

/// An argument whose details cannot be read says why where its material is (ATL-55.9: the
/// family panel is reached from its step card, which it then cannot draw). The control: an
/// argument whose details are recorded offers the panel and it opens, nothing refused.
#[test]
fn an_argument_whose_details_cannot_be_read_says_so_in_its_place() {
    let r = tiny();
    // Both arguments unbound, the second's details taken away.
    let mut planted = r.clone();
    for c in &mut planted.constants {
        for a in &mut c.arguments {
            a.set = None;
            a.via = None;
        }
    }
    let mode = planted.constants[0].arguments[1].clone();
    planted
        .constant_arguments
        .retain(|d| d.row.argument != mode.argument);
    let row = format!(
        "{} · {}",
        mode.function,
        atlas_ui::words::argument(mode.argument.1)
    );
    let clock = planted.constants[0].arguments[0].clone();
    let recorded = format!(
        "{} · {}",
        clock.function,
        atlas_ui::words::argument(clock.argument.1)
    );
    let f = r.arg_values[0].function.clone();
    let mut h = window(planted.clone(), vec![Tab::Constants], Some(f.clone()));
    h.state_mut().queue.turn(true);
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, &row).click();
    h.run_steps(6);
    assert!(
        h.query_all_by_label_contains("refused: ").next().is_some()
            || h.query_all_by_label_contains("was not recorded")
                .next()
                .is_some(),
        "the refusal is not drawn"
    );
    assert!(h.state().constants.panel.is_none(), "the panel opened");
    assert_eq!(h.state().status, None, "the status bar said it");
    // Control: an argument of the same project whose details are recorded offers the panel, and
    // it opens, nothing refused.
    let mut h = window(planted, vec![Tab::Constants], Some(f));
    h.state_mut().queue.turn(true);
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, &recorded).click();
    h.run_steps(6);
    h.query_all_by_role_and_label(Role::Button, atlas_ui::views::constants::MY_OWN)
        .next()
        .expect("the button")
        .click();
    h.run_steps(6);
    assert!(
        h.state().constants.panel.is_some(),
        "the panel did not open"
    );
    assert!(h.query_all_by_label_contains("refused: ").next().is_none());
}
