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
    app.dock = egui_dock::DockState::new(tabs);
    app.sel.function = Some(passes_second());
    // Tall, so the steps' every form is drawn whole.
    let mut h = support::harness_sized(app, (1440.0, 1800.0));
    h.run_steps(4);
    h
}

fn take(h: &mut H) {
    h.get_by_role_and_label(Role::Button, &format!("step name: Take {NAME}"))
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
    // Above the view: over the steps' first row, in the tab the edit was made from.
    let row = h.get_by_label("step name").rect();
    assert!(
        rect.bottom() <= row.top(),
        "the strip is not above the steps"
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
    // The ready step: tiny records it refused for this function.
    h.get_by_label("step ready").click();
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Fill in").click();
    h.run_steps(4);
    let before = h.state().atlas.revision();
    let tick = "ready: the entry says what it can";
    h.get_by_role_and_label(Role::CheckBox, tick).click();
    h.run_steps(4);
    assert_eq!(
        h.state().atlas.revision(),
        before,
        "a refused edit changed the revision"
    );
    // Beside the checkbox, saying nothing changed; never in the status bar.
    let why = "name the function first: every other choice hangs on its name";
    let refusal = h
        .query_all_by_label(&atlas_ui::blocks::refused::label(why))
        .next()
        .expect("the refusal beside the checkbox")
        .rect();
    let checkbox = h.get_by_role_and_label(Role::CheckBox, tick).rect();
    assert!(
        refusal.top() >= checkbox.bottom() && refusal.top() - checkbox.bottom() < 60.0,
        "the refusal is not beside its checkbox"
    );
    assert!(support::has(&h, atlas_ui::words::NOTHING_CHANGED));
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
    // The control: the confirmation is the view's it was made from; shown, the code view has none.
    h.state_mut().show_tab(Tab::Code);
    h.run_steps(4);
    assert_eq!(strip(&h), None, "the steps' strip is drawn above the C");
}
