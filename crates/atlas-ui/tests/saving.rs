//! ATL-55.11, board `Saving`, over tiny's recordings: the top bar's unsaved edits open their list
//! (each edit with what it did and where, Undo on the last), Undo there takes it back, Discard all
//! asks twice (Enter and Esc keep, only its own button discards), and Save all saves. Every check
//! with its control.

mod support;

use atlas_fake::Fake;
use atlas_ui::blocks::{saving, shell::unsaved_words};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::firmware::named;
use support::has;

type H = Harness<'static, AtlasUi>;

fn button(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(5);
}

fn is_button(h: &H, label: &str) -> bool {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .is_some()
}

/// tiny's sceTinyPassesSecond with its name taken: one unsaved edit.
fn one_edit() -> H {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Code);
    app.sel.function = Some(named("sceTinyPassesSecond"));
    let mut h = support::harness_of(app);
    h.run_steps(6);
    h.state_mut().show_tab(Tab::Steps);
    h.run_steps(4);
    button(&mut h, "Accept sceTinyPassesSecond");
    h
}

fn unsaved(h: &H) -> usize {
    let a = &h.state().atlas;
    a.unsaved(a.revision()).map(|u| u.edits()).unwrap_or(0)
}

#[test]
fn the_unsaved_edits_open_their_list_and_its_undo_takes_the_last_back() {
    let mut h = one_edit();
    assert_eq!(unsaved(&h), 1);
    button(&mut h, &unsaved_words(1));
    assert!(h.state().unsaved_open, "the list did not open");
    assert!(has(&h, saving::NOT_SAVED));
    let (words, under) = h.state().edits_said().remove(0);
    assert!(
        under.starts_with("libSceTiny · "),
        "no library or time: {under}"
    );
    assert!(has(&h, &format!("{words}, {under}")), "no row {words:?}");
    assert!(
        h.query_all_by_label_contains("Saving writes 1 file: names/libSceTiny.yaml")
            .next()
            .is_some(),
        "no file said"
    );
    button(&mut h, &format!("{} {words}", saving::UNDO));
    assert_eq!(unsaved(&h), 0, "Undo took nothing back");
    // Control: with nothing unsaved the words are no button and open nothing.
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Code);
    let h = support::harness_of(app);
    assert!(!is_button(&h, &unsaved_words(0)));
    assert!(!h.state().unsaved_open);
}

#[test]
fn discard_all_asks_twice_and_enter_and_esc_keep_the_edits() {
    let mut h = one_edit();
    button(&mut h, &unsaved_words(1));
    button(&mut h, saving::DISCARD_ALL);
    assert!(has(&h, &atlas_ui::words::discard_question(1)));
    h.key_press(Key::Enter);
    h.run_steps(4);
    assert_eq!(unsaved(&h), 1, "Enter discarded");
    assert!(!h.state().discard_open);
    button(&mut h, saving::DISCARD_ALL);
    h.key_press(Key::Escape);
    h.run_steps(4);
    assert_eq!(unsaved(&h), 1, "Esc discarded");
    // Control: its own button discards.
    button(&mut h, saving::DISCARD_ALL);
    button(&mut h, &atlas_ui::words::discard_button(1));
    assert_eq!(unsaved(&h), 0, "the button kept the edits");
    assert!(!h.state().unsaved_open);
}

#[test]
fn save_all_saves_every_edit() {
    let mut h = one_edit();
    button(&mut h, &unsaved_words(1));
    button(&mut h, saving::SAVE_ALL);
    assert_eq!(unsaved(&h), 0, "Save all left the edit");
    let a = &h.state().atlas;
    assert!(a.history(a.revision()).expect("answered").saved);
    // Control: before Save all the edit was there to save, and after it the bar has none.
    assert!(!is_button(&h, &unsaved_words(1)));
    let h = one_edit();
    assert_eq!(unsaved(&h), 1);
}
