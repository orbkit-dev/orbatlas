//! ATL-20: leaving a project with unsaved edits asks first, over atlas-fake's tiny recording, by
//! accessibility label: the window's close button, ⌘Q, the palette's Quit and opening another
//! project each ask, with the card of board `Saving` (ATL-55.11); Save and quit (or open) saves
//! then goes on, Quit (or open) without saving goes on, Stay and Esc stay, Enter is Save, and a
//! refused save keeps the window open with why. Control: with no edit, each goes on at once.

mod support;

use atlas_api::{Command, Edit, Refusal};
use atlas_fake::{Fake, FakeProjects, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers, ViewportCommand, ViewportEvent, ViewportId};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_of, has};

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

/// The tiny recording as the project at `root`.
fn at(root: &str) -> Recording {
    let mut r = tiny();
    if let Some(p) = r.project.as_mut() {
        p.root = root.into();
    }
    r
}

fn window(r: Recording) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::Project);
    app.projects = Some(Box::new(FakeProjects::new(vec![at("tiny"), at("other")])));
    let mut h = harness_of(app);
    h.run_steps(2);
    h
}

/// The recorded edit of `family` that leaves something unsaved.
fn leaving(family: &str) -> Edit {
    tiny()
        .unsaved
        .iter()
        .find(|(e, u)| e.family() == family && !u.is_empty())
        .map(|(e, _)| e.clone())
        .unwrap_or_else(|| panic!("no {family} edit leaves anything unsaved"))
}

/// One edit made, unsaved.
fn edit(h: &mut Harness<'_, AtlasUi>) {
    let atlas = &mut h.state_mut().atlas;
    let against = atlas.revision();
    atlas
        .command(Command {
            against,
            edit: leaving("returns"),
        })
        .expect("applied");
    h.run_steps(2);
}

fn unsaved(h: &Harness<'_, AtlasUi>) -> atlas_api::Unsaved {
    let a = &h.state().atlas;
    a.unsaved(a.revision()).expect("answered")
}

fn commands(h: &Harness<'_, AtlasUi>) -> Vec<ViewportCommand> {
    h.output()
        .viewport_output
        .get(&ViewportId::ROOT)
        .map(|v| v.commands.clone())
        .unwrap_or_default()
}

/// The window's close button pressed: one frame with the close request. The commands that frame
/// sent.
fn close(h: &mut Harness<'_, AtlasUi>) -> Vec<ViewportCommand> {
    h.input_mut()
        .viewports
        .entry(ViewportId::ROOT)
        .or_default()
        .events
        .push(ViewportEvent::Close);
    h.step();
    let sent = commands(h);
    h.run_steps(2);
    sent
}

/// The button `label` drawn last: the dialog's, over the page (ATL-55.5: the top bar has a Save
/// of its own).
fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .last()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(3);
}

/// The dialog is up, naming the project open.
fn asking(h: &Harness<'_, AtlasUi>) -> bool {
    // ATL-55.11, board `Saving`: the card says how many edits are not saved.
    let n = unsaved(h).edits();
    let shown = has(h, &atlas_ui::quit::not_saved_words(n));
    assert_eq!(
        shown,
        h.state().quit.open(),
        "the dialog and its state differ"
    );
    shown
}

fn closing(h: &Harness<'_, AtlasUi>) -> bool {
    h.state().quit.closing
}

#[test]
fn control_with_no_edit_the_window_closes_at_once_without_asking() {
    let mut h = window(tiny());
    assert!(unsaved(&h).is_empty());
    let sent = close(&mut h);
    assert!(!asking(&h), "asked with nothing unsaved");
    assert!(closing(&h));
    assert!(sent.contains(&ViewportCommand::Close), "{sent:?}");
    // The close that Close makes is let through: no CancelClose any more.
    let sent = close(&mut h);
    assert!(!sent.contains(&ViewportCommand::CancelClose), "{sent:?}");
}

#[test]
fn closing_with_an_edit_asks_and_cancel_keeps_the_window_and_the_edit() {
    let mut h = window(tiny());
    edit(&mut h);
    let sent = close(&mut h);
    assert!(sent.contains(&ViewportCommand::CancelClose), "{sent:?}");
    assert!(!sent.contains(&ViewportCommand::Close), "{sent:?}");
    assert!(asking(&h), "the window closed unasked");
    let u = unsaved(&h);
    let n = u.edits();
    let words = atlas_ui::quit::in_words(&u.libraries());
    assert_eq!(words, "In libSceTiny.");
    assert!(has(&h, &words), "no {words:?}");
    assert!(n > 0);
    for b in [
        atlas_ui::quit::QUIT_WITHOUT_SAVING,
        atlas_ui::quit::STAY,
        atlas_ui::quit::SAVE_AND_QUIT,
    ] {
        assert!(
            h.query_all_by_role_and_label(Role::Button, b)
                .next()
                .is_some(),
            "no {b}"
        );
    }
    // While it asks, a second close asks nothing more and closes nothing.
    let sent = close(&mut h);
    assert!(sent.contains(&ViewportCommand::CancelClose), "{sent:?}");
    button(&mut h, atlas_ui::quit::STAY);
    assert!(!asking(&h));
    assert!(!closing(&h));
    assert_eq!(unsaved(&h), u, "Cancel changed what is unsaved");
}

#[test]
fn esc_cancels() {
    let mut h = window(tiny());
    edit(&mut h);
    close(&mut h);
    assert!(asking(&h));
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!asking(&h), "Esc left the dialog up");
    assert!(!closing(&h));
    assert!(!unsaved(&h).is_empty());
}

#[test]
fn dont_save_closes_and_saves_nothing() {
    let mut h = window(tiny());
    edit(&mut h);
    close(&mut h);
    h.query_all_by_role_and_label(Role::Button, atlas_ui::quit::QUIT_WITHOUT_SAVING)
        .next()
        .expect("Quit without saving")
        .click();
    h.step();
    let sent = commands(&h);
    h.run_steps(2);
    assert!(sent.contains(&ViewportCommand::Close), "{sent:?}");
    assert!(closing(&h));
    assert!(!unsaved(&h).is_empty(), "Don't Save saved");
    let a = &h.state().atlas;
    assert!(!a.history(a.revision()).expect("answered").saved);
}

#[test]
fn save_saves_then_closes() {
    let mut h = window(tiny());
    edit(&mut h);
    close(&mut h);
    h.query_all_by_role_and_label(Role::Button, atlas_ui::quit::SAVE_AND_QUIT)
        .last()
        .expect("Save and quit")
        .click();
    h.step();
    let sent = commands(&h);
    h.run_steps(2);
    assert!(sent.contains(&ViewportCommand::Close), "{sent:?}");
    assert!(closing(&h));
    assert!(unsaved(&h).is_empty(), "Save left edits unsaved");
    let a = &h.state().atlas;
    assert!(a.history(a.revision()).expect("answered").saved);
}

#[test]
fn enter_is_save() {
    let mut h = window(tiny());
    edit(&mut h);
    close(&mut h);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(closing(&h), "Enter did not save and close");
    assert!(unsaved(&h).is_empty());
}

#[test]
fn a_refused_save_keeps_the_window_open_with_why() {
    let mut r = tiny();
    let why = "names/libSceTiny.yaml changed on disk since it was read";
    for (e, a) in &mut r.commands {
        if matches!(e, Edit::Save { .. }) {
            *a = Err(Refusal::Refused {
                field: None,
                why: why.into(),
            });
        }
    }
    let mut h = window(r);
    edit(&mut h);
    close(&mut h);
    save_and_go(&mut h);
    assert!(!closing(&h), "a refused save closed the window");
    assert!(asking(&h), "a refused save put the dialog away");
    assert!(
        has(&h, &format!("Not saved: {}", atlas_ui::words::plain(why))),
        "the refusal is not shown"
    );
    assert!(!unsaved(&h).is_empty());
    // Control: Don't Save still closes.
    leave_unsaved(&mut h);
    assert!(closing(&h));
}

#[test]
fn cmd_q_and_file_quit_ask_and_with_no_edit_quit_at_once() {
    let mut h = window(tiny());
    edit(&mut h);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Q);
    h.run_steps(3);
    assert!(asking(&h), "⌘Q quit unasked");
    button(&mut h, atlas_ui::quit::STAY);
    support::command(&mut h, "Quit");
    assert!(asking(&h), "the palette's Quit quit unasked");
    assert!(!closing(&h));
    button(&mut h, atlas_ui::quit::STAY);
    // Control: with no edit, ⌘Q and the palette's Quit quit at once.
    for by_menu in [false, true] {
        let mut h = window(tiny());
        if by_menu {
            support::command(&mut h, "Quit");
        } else {
            h.key_press_modifiers(Modifiers::COMMAND, Key::Q);
            h.run_steps(3);
        }
        assert!(!asking(&h));
        assert!(
            closing(&h),
            "{} did not quit",
            if by_menu {
                "the palette's Quit"
            } else {
                "⌘Q"
            }
        );
    }
}

fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    // ATL-55.10: the project's dialog, in the result's place, opened where it is not.
    if h.query_by_role_and_label(Role::TextInput, field).is_none() {
        button(h, atlas_ui::words::OPEN_ANOTHER);
    }
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(2);
}

fn root(h: &Harness<'_, AtlasUi>) -> String {
    let a = &h.state().atlas;
    a.project(a.revision()).expect("a project").root
}

#[test]
fn opening_another_project_asks_and_goes_on_as_answered() {
    let mut h = window(at("tiny"));
    edit(&mut h);
    type_into(&mut h, "project directory", "other");
    button(&mut h, "Open");
    assert!(asking(&h), "another project opened unasked");
    assert_eq!(root(&h), "tiny");
    button(&mut h, atlas_ui::quit::STAY);
    assert_eq!(root(&h), "tiny", "Cancel opened it");
    assert!(!unsaved(&h).is_empty());
    // Save: saved, then opened.
    button(&mut h, "Open");
    assert!(asking(&h));
    save_and_go(&mut h);
    assert_eq!(root(&h), "other", "Save did not open it");
    assert!(!closing(&h), "opening a project closed the window");
    // Don't Save, by the directory, from a recent project and from Create.
    edit(&mut h);
    type_into(&mut h, "project directory", "tiny");
    button(&mut h, "Open");
    assert!(asking(&h));
    leave_unsaved(&mut h);
    assert_eq!(root(&h), "tiny");
    edit(&mut h);
    button(&mut h, atlas_ui::words::OPEN_ANOTHER);
    button(&mut h, "Open other");
    assert!(asking(&h), "a recent project opened unasked");
    assert_eq!(root(&h), "tiny");
    leave_unsaved(&mut h);
    assert_eq!(root(&h), "other");
    edit(&mut h);
    type_into(&mut h, "new project directory", "fresh");
    button(&mut h, atlas_ui::words::CREATE);
    assert!(asking(&h), "a project was made unasked");
    leave_unsaved(&mut h);
    assert_eq!(root(&h), "fresh");
    // Control: with no edit, another project opens at once.
    type_into(&mut h, "project directory", "other");
    button(&mut h, "Open");
    assert!(!asking(&h));
    assert_eq!(root(&h), "other");
}

/// ATL-38: closing at once after an edit, over a slow project asked on the worker, asks: what was
/// unsaved before the edit, which the views show meanwhile, never settles it. The control: that
/// answer is there to be shown, and says nothing is unsaved.
#[test]
fn closing_right_after_an_edit_over_a_slow_project_asks() {
    use std::time::{Duration, Instant};
    let (probe, _) = support::probe::Probe::new(Fake::new(tiny()), Duration::from_millis(300));
    let mut app = AtlasUi::in_background(Box::new(probe), None, atlas_ui::cache::BUDGET);
    app.show_tab(Tab::Project);
    let mut h = harness_of(app);
    let start = Instant::now();
    while !unsaved_now(&h).is_some_and(|u| u.is_empty()) {
        assert!(start.elapsed() < Duration::from_secs(30), "never answered");
        std::thread::sleep(Duration::from_millis(20));
        h.run_steps(1);
    }
    let atlas = &mut h.state_mut().atlas;
    let against = atlas.revision();
    atlas
        .command(Command {
            against,
            edit: leaving("returns"),
        })
        .expect("applied");
    // Control: what was unsaved before the edit is shown meanwhile, and it is nothing.
    let a = &h.state().atlas;
    let at = a.revision();
    let (before, of) = atlas_ui::cache::answered(at, || a.unsaved(at));
    assert_ne!(at, of, "what is unsaved now answered at once");
    assert!(before.expect("answered before").is_empty());
    let sent = close(&mut h);
    assert!(!sent.contains(&ViewportCommand::Close), "{sent:?}");
    assert!(!closing(&h), "closed on what was unsaved before the edit");
    let start = Instant::now();
    while !h.state().quit.open() {
        assert!(start.elapsed() < Duration::from_secs(30), "never asked");
        std::thread::sleep(Duration::from_millis(20));
        h.run_steps(1);
    }
    assert!(!closing(&h));
}

/// What is unsaved at the revision now, where it has answered.
fn unsaved_now(h: &Harness<'_, AtlasUi>) -> Option<atlas_api::Unsaved> {
    let a = &h.state().atlas;
    let at = a.revision();
    match atlas_ui::cache::answered(at, || a.unsaved(at)) {
        (Ok(u), of) if of == at => Some(u),
        _ => None,
    }
}

/// The card's Quit without saving, or Open without saving where another project is opened.
fn leave_unsaved(h: &mut Harness<'_, AtlasUi>) {
    let label = [
        atlas_ui::quit::QUIT_WITHOUT_SAVING,
        atlas_ui::quit::OPEN_WITHOUT_SAVING,
    ]
    .into_iter()
    .find(|l| {
        h.query_all_by_role_and_label(Role::Button, l)
            .next()
            .is_some()
    })
    .expect("the card's way on without saving");
    button(h, label);
}

/// The card's Save and quit, or Save and open.
fn save_and_go(h: &mut Harness<'_, AtlasUi>) {
    let label = [atlas_ui::quit::SAVE_AND_QUIT, atlas_ui::quit::SAVE_AND_OPEN]
        .into_iter()
        .find(|l| {
            h.query_all_by_role_and_label(Role::Button, l)
                .next()
                .is_some()
        })
        .expect("the card's Save");
    button(h, label);
}

/// ATL-62: a save that writes what passes and refuses a file leaves edits unsaved, so Save and
/// quit stays, saying so, the edits of the file refused still listed. The control is
/// `save_saves_then_closes`: a save that writes everything closes the window.
#[test]
fn a_save_that_leaves_edits_unsaved_keeps_the_window_open() {
    let mut r = tiny();
    let returns = leaving("returns");
    let files = r
        .unsaved
        .iter()
        .find(|(e, _)| *e == returns)
        .map(|(_, u)| u.files.clone())
        .expect("what it leaves unsaved");
    let f = files.first().expect("a file");
    r.save_refused = vec![atlas_api::FileRefused {
        library: f.library.clone(),
        file: f.file.clone(),
        platform: None,
        path: format!("names/{}.yaml", f.library),
        why: "not saved".into(),
        changed_on_disk: false,
        faults: vec![],
        edit: None,
    }];
    let mut h = window(r);
    edit(&mut h);
    close(&mut h);
    save_and_go(&mut h);
    assert!(
        !closing(&h),
        "a save that left edits unsaved closed the window"
    );
    assert!(asking(&h));
    assert!(has(
        &h,
        &format!("Not saved: {}", atlas_ui::quit::NOT_ALL_WRITTEN)
    ));
    assert!(!unsaved(&h).is_empty());
}
