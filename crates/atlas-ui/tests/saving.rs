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

// --- ATL-62: saving per file -----------------------------------------------------------------

/// tiny's recording with its save refusing libSceTiny's names file for sceTinyPassesSecond's
/// name step, as atlas-app's report says it, the edit it was refused for at `edit` of Undo's list.
fn refusing(edit: Option<usize>) -> atlas_fake::Recording {
    let mut r = Fake::tiny().recording().clone();
    r.save_refused = vec![atlas_api::FileRefused {
        library: "libSceTiny".into(),
        file: "names".into(),
        platform: None,
        path: "names/libSceTiny.yaml".into(),
        why: "not saved names/libSceTiny.yaml: 1 contradiction(s)".into(),
        changed_on_disk: false,
        faults: vec![atlas_api::SaveFault {
            function: Some(named("sceTinyPassesSecond")),
            step: Some("name".into()),
            position: None,
            code: "missing-returns".into(),
            message: "a return type is required".into(),
        }],
        edit,
    }];
    r
}

/// An edit tiny's recording answers that leaves only a file of `kind` unsaved, other than
/// `but`.
fn an_edit_of(r: &atlas_fake::Recording, kind: &str, but: &[atlas_api::Edit]) -> atlas_api::Edit {
    r.unsaved
        .iter()
        .find(|(e, u)| {
            !but.contains(e)
                && r.commands.iter().any(|(c, a)| c == e && a.is_ok())
                && !u.files.is_empty()
                && u.files
                    .iter()
                    .all(|f| f.file == kind && !f.parts.is_empty())
        })
        .map(|(e, _)| e.clone())
        .unwrap_or_else(|| panic!("no edit of {kind} alone recorded"))
}

/// sceTinyPassesSecond named from its step (names/), then `then` sent: two unsaved edits.
fn two_edits(r: atlas_fake::Recording, then: atlas_api::Edit) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::Code);
    app.sel.function = Some(named("sceTinyPassesSecond"));
    let mut h = support::harness_of(app);
    h.run_steps(6);
    h.state_mut().show_tab(Tab::Steps);
    h.run_steps(4);
    button(&mut h, "Accept sceTinyPassesSecond");
    let against = h.state().atlas.revision();
    h.state_mut()
        .atlas
        .command(atlas_api::Command {
            against,
            edit: then,
        })
        .unwrap_or_else(|r| panic!("{r}"));
    h.run_steps(4);
    assert_eq!(undo_list(&h).len(), 2);
    h
}

fn save_all(h: &mut H) {
    button(h, &unsaved_words(unsaved(h)));
    button(h, saving::SAVE_ALL);
    h.run_steps(4);
}

fn undo_list(h: &H) -> Vec<String> {
    let a = &h.state().atlas;
    a.history(a.revision()).expect("answered").undo
}

/// ATL-62 (docs/ui/redesign.md 12.9, board `Saving`): a save writes every file whose check
/// passes; the file refused is named under Save with why, each edit marked written or not, Go to
/// it and Undo that edit. The edit of the file written is gone from the list, the refused one's
/// stays; Undo that edit takes it back. The control: the same edits with nothing refused are
/// written whole, and no card is drawn.
#[test]
fn a_save_writes_what_passes_and_names_the_file_it_refused() {
    let r = refusing(Some(0));
    let name = Fake::tiny()
        .recording()
        .commands
        .iter()
        .find(|(e, _)| matches!(e, atlas_api::Edit::FunctionName { .. }))
        .map(|(e, _)| e.clone())
        .into_iter()
        .collect::<Vec<_>>();
    let other = an_edit_of(&r, "annotations", &name);
    let mut h = two_edits(r, other.clone());
    save_all(&mut h);
    let words = atlas_ui::words::saved_of(1, 2);
    assert!(has(&h, &words), "no {words:?} under Save");
    let part = h.state().saved_partly.clone().expect("the card's state");
    assert_eq!(
        vec![true, false],
        part.edits.iter().map(|(_, s)| *s).collect::<Vec<_>>()
    );
    assert!(has(&h, &format!("✓ {}", part.edits[0].0)));
    assert!(has(&h, &format!("✗ {}", part.edits[1].0)));
    assert!(h
        .query_all_by_label_contains(
            "names/libSceTiny.yaml was not written: a return type is required."
        )
        .next()
        .is_some());
    assert!(is_button(&h, atlas_ui::words::GO_TO_IT));
    assert_eq!(1, undo_list(&h).len(), "the edit written is still to undo");
    let a = &h.state().atlas;
    let left: Vec<String> = a
        .unsaved(a.revision())
        .expect("unsaved")
        .files
        .iter()
        .filter(|f| !f.parts.is_empty())
        .map(|f| f.file.clone())
        .collect();
    assert_eq!(
        vec!["names".to_string()],
        left,
        "what passed was not written"
    );
    button(&mut h, atlas_ui::words::UNDO_THAT_EDIT);
    assert!(undo_list(&h).is_empty(), "Undo that edit took nothing back");
    assert_eq!(0, unsaved(&h));
    assert!(h.state().saved_partly.is_none(), "the card stayed");

    // Control: nothing refused, both written, no card.
    let r = Fake::tiny().recording().clone();
    let other = an_edit_of(&r, "annotations", &name);
    let mut h = two_edits(r, other);
    save_all(&mut h);
    assert!(!has(&h, &atlas_ui::words::saved_of(1, 2)));
    assert!(h.state().saved_partly.is_none());
    assert!(undo_list(&h).is_empty());
    assert_eq!(0, unsaved(&h));
}

/// ATL-62: Go to it (Enter) opens the step the contradiction is fixed at. The control: Esc
/// closes the card and goes nowhere.
#[test]
fn go_to_it_opens_the_step_the_refused_file_is_fixed_at() {
    let r = refusing(Some(0));
    let other = an_edit_of(&r, "annotations", &[]);
    let mut h = two_edits(r.clone(), other.clone());
    h.state_mut().sel.function = Some(named("sceTinyTakesPath"));
    h.run_steps(4);
    save_all(&mut h);
    h.key_press(Key::Enter);
    h.run_steps(4);
    let f = named("sceTinyPassesSecond");
    assert_eq!(h.state().sel.function.as_ref(), Some(&f));
    let steps = h
        .state()
        .atlas
        .steps(h.state().atlas.revision(), &f)
        .expect("its steps");
    let at = steps.steps.iter().position(|s| s.kind == "name");
    assert_eq!(h.state().sel.step, at, "not at the name step");
    assert!(h.state().saved_partly.is_none());
    // Control: Esc closes it, and the function worked on stays.
    let mut h = two_edits(r, other);
    h.state_mut().sel.function = Some(named("sceTinyTakesPath"));
    h.run_steps(4);
    save_all(&mut h);
    h.key_press(Key::Escape);
    h.run_steps(4);
    assert!(h.state().saved_partly.is_none());
    assert_eq!(
        h.state().sel.function.as_ref(),
        Some(&named("sceTinyTakesPath"))
    );
}

/// ATL-62 with docs/ui/redesign.md 11.6 (Undo is linear): where the edit the file was refused for
/// is not the last, the card says what Undo takes back first and offers Undo the last edit, which
/// takes back the last one, never the other first. The control: the edit the last one, Undo that
/// edit.
#[test]
fn undo_takes_back_the_last_edit_first_and_the_card_says_so() {
    let r = refusing(Some(1));
    let name: Vec<atlas_api::Edit> = r
        .commands
        .iter()
        .filter(|(e, _)| matches!(e, atlas_api::Edit::FunctionName { .. }))
        .map(|(e, _)| e.clone())
        .collect();
    let other = an_edit_of(&r, "names", &name);
    let mut h = two_edits(r, other.clone());
    save_all(&mut h);
    assert!(has(&h, &atlas_ui::words::saved_of(0, 2)));
    let undo = undo_list(&h);
    assert_eq!(2, undo.len(), "both edits of the file refused stay");
    let last = h.state().edits_said()[0].0.clone();
    assert!(
        h.query_all_by_label_contains(&atlas_ui::words::undo_first(&last, 1))
            .next()
            .is_some(),
        "the card does not say what Undo takes back first"
    );
    assert!(!is_button(&h, atlas_ui::words::UNDO_THAT_EDIT));
    button(&mut h, atlas_ui::words::UNDO_THE_LAST);
    assert_eq!(
        &undo[1..],
        undo_list(&h).as_slice(),
        "Undo took back another"
    );
    // Control: the edit the last one, the card offers to undo it.
    let mut h = two_edits(refusing(Some(0)), other);
    save_all(&mut h);
    assert!(is_button(&h, atlas_ui::words::UNDO_THAT_EDIT));
    assert!(!is_button(&h, atlas_ui::words::UNDO_THE_LAST));
}

/// ATL-62: a file changed on disk since it was read is not written over unasked; the card says
/// so, with Write mine over it, which saves again confirming that file alone, and the edits are
/// then written. The control: Esc leaves the file as it is on disk and the edit unsaved.
#[test]
fn a_file_changed_on_disk_is_written_over_only_when_asked() {
    let path = "names/libSceTiny.yaml".to_string();
    let on_disk = || {
        let mut r = refusing(Some(0));
        r.save_refused[0].changed_on_disk = true;
        r.save_refused[0].faults.clear();
        r.commands.push((
            atlas_api::Edit::Save {
                confirmed: vec![path.clone()],
            },
            Ok(format!("saved {path}")),
        ));
        r
    };
    let other = an_edit_of(&on_disk(), "annotations", &[]);
    let mut h = two_edits(on_disk(), other.clone());
    save_all(&mut h);
    assert!(h
        .query_all_by_label_contains("names/libSceTiny.yaml changed on disk since it was read")
        .next()
        .is_some());
    assert!(!is_button(&h, atlas_ui::words::GO_TO_IT));
    assert_eq!(1, undo_list(&h).len());
    button(&mut h, atlas_ui::words::WRITE_MINE);
    h.run_steps(4);
    assert!(undo_list(&h).is_empty(), "the file was not written over");
    assert_eq!(0, unsaved(&h));
    assert!(h.state().saved_partly.is_none());
    // Control: Esc writes nothing over it.
    let mut h = two_edits(on_disk(), other);
    save_all(&mut h);
    h.key_press(Key::Escape);
    h.run_steps(4);
    assert_eq!(1, undo_list(&h).len());
    assert!(unsaved(&h) > 0);
}
