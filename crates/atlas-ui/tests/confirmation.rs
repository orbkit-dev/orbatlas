//! ATL-55.3: the confirmation strip (docs/ui/redesign.md rule 6, board `Main`). After each edit a
//! strip above the view it was made from says what just changed, in plain words, with Undo beside
//! it; Undo takes the last edit back (linear, as History is) and the strip says what it took back;
//! Redo, where it stays (the Edit menu, ⇧⌘Z), does it again. Over tiny's recording. Every check
//! with its control.

mod support;

use atlas_api::FunctionId;
use atlas_fake::Fake;
use atlas_ui::blocks::confirmation::{LABEL, UNDO};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

type H = Harness<'static, AtlasUi>;

/// tiny's sceTinyPassesSecond: not named yet, its name step offering ps4libdoc's name to take.
const NAME: &str = "sceTinyPassesSecond";

fn passes_second() -> FunctionId {
    Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| c.name == NAME)
        .map(|c| c.function.clone())
        .expect("tiny records sceTinyPassesSecond's C")
}

fn window(tabs: Vec<Tab>) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    for t in tabs.iter().rev() {
        app.show_tab(*t);
    }
    app.sel.function = Some(passes_second());
    // Tall, so the steps' every form is drawn whole.
    let mut h = support::harness_sized(app, (1440.0, 1800.0));
    h.run_steps(4);
    h
}

/// The name step's card's one button: ps4libdoc's name accepted (ATL-55.4).
fn take(h: &mut H) {
    h.get_by_role_and_label(Role::Button, &format!("Accept {NAME}"))
        .click();
    h.run_steps(4);
}

/// The strip drawn, with what it says.
fn strip(h: &H) -> Option<(egui::Rect, String)> {
    let head = format!("{LABEL}: ");
    let found = h.query_all_by_label_contains(&head).next().map(|n| {
        // A label's words are its value.
        let words = n.value().unwrap_or_default();
        (
            n.rect(),
            words.strip_prefix(&head).unwrap_or_default().to_string(),
        )
    });
    found
}

fn undo_button(h: &H) -> Option<egui::Rect> {
    h.query_all_by_role_and_label(Role::Button, UNDO)
        .next()
        .map(|n| n.rect())
}

fn name_done(h: &H) -> bool {
    let app = h.state();
    app.atlas
        .steps(app.atlas.revision(), &passes_second())
        .is_ok_and(|s| s.steps[0].state == atlas_api::StepState::Done)
}

#[test]
fn an_edit_says_what_changed_above_its_view_and_undo_takes_it_back() {
    let mut h = window(vec![Tab::Steps]);
    // Control: before any edit there is no strip.
    assert_eq!(strip(&h), None, "a strip before any edit");
    let before = h.state().atlas.revision();
    take(&mut h);
    assert_eq!(h.state().atlas.revision().0, before.0 + 1);
    assert!(name_done(&h));
    let (rect, said) = strip(&h).expect("no strip after the edit");
    assert_eq!(said, format!("Named {NAME}"));
    // Above the step card, under the result (board Main), in the tab the edit was made from.
    let card = h
        .query_all_by_label_contains("next step: ")
        .next()
        .expect("the step card")
        .rect();
    let result = h
        .query_all_by_label_contains("result: ")
        .next()
        .expect("the result")
        .rect();
    assert!(
        rect.bottom() <= card.top() && rect.top() >= result.bottom(),
        "the strip is not between the result and the step card"
    );
    let tab = h.state().tab_rect(Tab::Steps).expect("the steps' tab");
    assert!(
        tab.contains_rect(rect),
        "the strip is not in the steps' tab"
    );
    let undo = undo_button(&h).expect("no Undo beside what changed");
    assert!(rect.contains_rect(undo), "Undo is not in the strip");
    // The status bar says nothing of it.
    assert_eq!(h.state().status, None);

    // Undo: the edit taken back, the strip saying what it took back, with no Undo of its own.
    h.get_by_role_and_label(Role::Button, UNDO).click();
    h.run_steps(4);
    assert!(!name_done(&h), "Undo did not take the name back");
    assert_eq!(h.state().atlas.revision().0, before.0 + 2);
    let history = h
        .state()
        .atlas
        .history(h.state().atlas.revision())
        .expect("history");
    assert!(history.undo.is_empty() && history.redo.len() == 1);
    let (_, said) = strip(&h).expect("no strip after Undo");
    assert_eq!(said, format!("Undone: Named {NAME}"));
    assert_eq!(undo_button(&h), None, "Undo offered for what is undone");

    // Redo stays where it is: ⇧⌘Z does it again, and Undo is offered again.
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run_steps(4);
    assert!(name_done(&h), "Redo did not do it again");
    let (_, said) = strip(&h).expect("no strip after Redo");
    assert_eq!(said, format!("Done again: Named {NAME}"));
    assert!(undo_button(&h).is_some());
}

/// A refused edit changes nothing and says so beside its control; the strip still says the last
/// edit made, and its Undo takes back that one, the last, not the refused one (linear, as History
/// is). A save then is said with no Undo: a save is not undone.
#[test]
fn a_refused_edit_leaves_the_strip_and_undo_takes_back_the_last_made() {
    let mut h = window(vec![Tab::Steps]);
    take(&mut h);
    // The name again, typed so it does not hash to the NID: tiny records it refused.
    h.get_by_label("step name").click();
    h.run_steps(4);
    let wrong = format!("{NAME}Wrong");
    h.get_by_role_and_label(Role::TextInput, "name").click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_role_and_label(Role::TextInput, "name")
        .type_text(&wrong);
    h.run_steps(4);
    let before = h.state().atlas.revision();
    h.get_by_role_and_label(Role::Button, "Set the name")
        .click();
    h.run_steps(4);
    assert_eq!(
        h.state().atlas.revision(),
        before,
        "a refused edit changed the revision"
    );
    // In the card, beside what caused it, saying what holds; never in the status bar.
    let refusal = h
        .query_all_by_label_contains("refused: ")
        .next()
        .expect("the refusal in the card")
        .rect();
    let field = h.get_by_role_and_label(Role::TextInput, "name").rect();
    assert!(
        refusal.top() >= field.bottom() && refusal.top() - field.bottom() < 80.0,
        "the refusal is not beside its field"
    );
    assert!(support::has(&h, "Nothing was saved."));
    assert_eq!(
        support::value_of(&h, "name").as_deref(),
        Some(wrong.as_str())
    );
    assert_eq!(h.state().status, None);
    let (_, said) = strip(&h).expect("the strip");
    assert_eq!(
        said,
        format!("Named {NAME}"),
        "the strip forgot the last edit made"
    );
    // Undo: the name, the last edit made, taken back.
    h.get_by_role_and_label(Role::Button, UNDO).click();
    h.run_steps(4);
    assert!(!name_done(&h), "Undo did not take back the last edit made");
    assert_eq!(
        strip(&h).map(|s| s.1),
        Some(format!("Undone: Named {NAME}"))
    );
    // Redo, then a save: said, neutral, and no Undo.
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run_steps(4);
    assert!(undo_button(&h).is_some());
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run_steps(4);
    let (_, said) = strip(&h).expect("no strip after the save");
    assert_eq!(said, atlas_ui::words::plain(&said), "not plain");
    assert_eq!(undo_button(&h), None, "Undo offered after a save");
}

/// An edit made in the code view is said above the code view, not above the steps.
#[test]
fn the_strip_is_drawn_above_the_view_the_edit_was_made_from() {
    let mut h = window(vec![Tab::Steps, Tab::Code]);
    h.state_mut().show_tab(Tab::Steps);
    h.run_steps(2);
    take(&mut h);
    assert!(h
        .state()
        .confirmation
        .as_ref()
        .is_some_and(|c| c.tab == Tab::Steps));
    // The control: the confirmation is the view's it was made from; the code view, drawn beside
    // the steps (ATL-55.5), has none.
    h.state_mut().show_tab(Tab::Code);
    h.run_steps(4);
    let (at, _) = strip(&h).expect("the steps' strip");
    let code = h.state().tab_rect(Tab::Code).expect("the C");
    let steps = h.state().tab_rect(Tab::Steps).expect("the steps");
    assert!(
        !code.intersects(at),
        "the steps' strip is drawn above the C"
    );
    assert!(steps.contains_rect(at), "the strip is not the steps'");
}
