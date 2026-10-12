//! ATL-55.11, board `Palette`, over tiny's recordings: the step card's own button run from the
//! palette takes the step as the card does; a function found and opened is worked on, and with
//! ⌘Enter is read without leaving the step; the `?` key shows the shortcut sheet where it is typed
//! into nothing; the next function of your move. Every check with its control.

mod support;

use atlas_fake::Fake;
use atlas_ui::blocks::palette::FIELD_NAME;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::firmware::named;
use support::has;

type H = Harness<'static, AtlasUi>;

fn window(f: &str) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Code);
    app.sel.function = Some(named(f));
    let mut h = support::harness_of(app);
    h.run_steps(6);
    h
}

fn unsaved(h: &H) -> usize {
    let a = &h.state().atlas;
    a.unsaved(a.revision()).map(|u| u.edits()).unwrap_or(0)
}

#[test]
fn the_step_card_s_button_runs_from_the_palette() {
    let mut h = window("sceTinyPassesSecond");
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(4);
    assert!(has(&h, "Here: sceTinyPassesSecond, step \"name\""));
    h.query_all_by_role_and_label(Role::Button, "Accept sceTinyPassesSecond Enter")
        .next()
        .expect("the card's button in the palette")
        .click();
    h.run_steps(8);
    assert_eq!(unsaved(&h), 1, "the palette's Accept took nothing");
    // Control: Esc instead runs nothing.
    let mut h = window("sceTinyPassesSecond");
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(4);
    h.key_press(Key::Escape);
    h.run_steps(4);
    assert_eq!(unsaved(&h), 0);
}

#[test]
fn a_function_found_is_opened_or_read_without_leaving_the_step() {
    let find = |keep: bool| {
        let mut h = window("sceTinyPassesSecond");
        h.key_press_modifiers(Modifiers::COMMAND, Key::K);
        h.run_steps(3);
        h.get_by_role_and_label(Role::TextInput, FIELD_NAME)
            .type_text("Takes");
        h.run_steps(6);
        let m = if keep {
            Modifiers::COMMAND
        } else {
            Modifiers::NONE
        };
        h.key_press_modifiers(m, Key::Enter);
        h.run_steps(6);
        h
    };
    let h = find(false);
    assert_eq!(h.state().sel.function, Some(named("sceTinyTakesPath")));
    assert!(h.state().sel.follow.is_none());
    // Control: ⌘Enter keeps the function worked on and reads the one found.
    let h = find(true);
    assert_eq!(h.state().sel.function, Some(named("sceTinyPassesSecond")));
    assert_eq!(
        h.state().code.followed.clone(),
        Some(named("sceTinyTakesPath"))
    );
}

#[test]
fn the_question_mark_shows_the_sheet_where_it_is_typed_into_nothing() {
    let mut h = window("sceTinyTakesPath");
    h.event(egui::Event::Text("?".into()));
    h.run_steps(4);
    assert!(h.state().sheet, "? showed no sheet");
    assert!(has(&h, atlas_ui::blocks::shortcut_sheet::MENUS));
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!h.state().sheet);
    // Control: typed into the palette's field it is text, not the sheet.
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, FIELD_NAME)
        .type_text("?");
    h.run_steps(3);
    assert!(!h.state().sheet);
    assert_eq!(h.state().palette.query, "?");
}

#[test]
fn the_next_function_of_your_move_is_opened() {
    let mut h = window("sceTinyTakesPath");
    let before = h.state().sel.function.clone();
    support::command(&mut h, "The next function in your queue");
    let after = h.state().sel.function.clone();
    assert_ne!(after, before, "the same function");
    // Control: it is one of your move.
    let a = &h.state().atlas;
    let list = a
        .function_list(a.revision(), &atlas_api::ListQuery::of("libSceTiny"))
        .expect("the list");
    assert!(list
        .groups
        .iter()
        .filter(|g| g.group == "exhausted")
        .flat_map(|g| &g.rows)
        .any(|r| Some(&r.function) == after.as_ref()));
}

/// ATL-77: in a set's queue, the next function of your move in another library opens that
/// library at it by the open path a row click takes: the library switched, the status says so,
/// its steps shown, the set kept. The control: in this library's own queue it stays in it.
#[test]
fn the_next_function_in_another_library_of_the_set_opens_that_library() {
    // sceTinyCallerOne, the member of libSceTinyCaller.
    let caller = atlas_api::FunctionId {
        library: "libSceTinyCaller".into(),
        function: "ojRZtAEqu7w".into(),
    };
    // The caller's member planted in your move.
    let mut r = Fake::tiny().recording().clone();
    for (q, answer) in &mut r.function_views.lists {
        let (Ok(l), Some("tiny")) = (answer, q.set.as_deref()) else {
            continue;
        };
        let mut moved = Vec::new();
        for g in l.groups.iter_mut() {
            moved.extend(g.rows.extract_if(.., |row| row.function == caller));
        }
        if let Some(g) = l.groups.iter_mut().find(|g| g.group == "exhausted") {
            g.rows.extend(moved);
        }
    }
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::Code);
    app.sel.function = Some(named("sceTinyTakesPath"));
    app.functions.set = Some("tiny".into());
    let mut h = support::harness_of(app);
    h.run_steps(6);
    support::command(&mut h, "The next function in your queue");
    h.run_steps(6);
    assert_eq!(h.state().sel.function.as_ref(), Some(&caller));
    assert_eq!(h.state().status.as_deref(), Some("libSceTinyCaller opened"));
    assert!(h.state().opening.is_none());
    assert_eq!(h.state().functions.set.as_deref(), Some("tiny"));
    assert!(h.state().shown(Tab::Steps), "not at its steps");
    // Control: the library's own queue, its next function is of this library, none opened.
    let mut h = window("sceTinyTakesPath");
    support::command(&mut h, "The next function in your queue");
    h.run_steps(6);
    let after = h.state().sel.function.clone().expect("a function");
    assert_eq!(after.library, "libSceTiny");
    assert_ne!(h.state().status.as_deref(), Some("libSceTiny opened"));
}
