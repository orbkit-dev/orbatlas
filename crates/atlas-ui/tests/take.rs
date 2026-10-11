//! ATL-22, ATL-55.4: a step whose value has a best proposal is taken from its card's one button,
//! over atlas-fake's recording of atlas-app over tiny.c, by accessibility label: one click on
//! `Accept sceTinyPassesSecond` names the function as ps4libdoc does, in one edit and one undo
//! step, and the card moves to the next step, also when the steps after the edit are Loading. A
//! name typed that does not hash to the NID is refused in the card, the proposal offered as the
//! fix. Every check with its control.

mod support;

use std::time::Duration;

use atlas_api::{FunctionId, StepState, Steps};
use atlas_fake::Fake;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::probe::Probe;
use support::{harness_sized, has};

const TALL: (f32, f32) = (1440.0, 2200.0);
const NAME: &str = "sceTinyPassesSecond";
const TAKE: &str = "Accept sceTinyPassesSecond";

fn f(nid: &str) -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: nid.into(),
    }
}

/// sceTinyPassesSecond: no names entry, and ps4libdoc's name hashing to its NID.
fn passes_second() -> FunctionId {
    f("1ZoQ5gVVHjk")
}

/// A function of tiny ps4libdoc does not name.
fn unknown() -> FunctionId {
    f("pl1SObUN+Jg")
}

fn window(app: AtlasUi, function: FunctionId) -> AtlasUi {
    let mut app = app;
    app.show_tab(Tab::Steps);
    app.sel.function = Some(function);
    app
}

fn steps_of(function: FunctionId) -> Harness<'static, AtlasUi> {
    let mut h = harness_sized(window(AtlasUi::new(Box::new(Fake::tiny())), function), TALL);
    h.run_steps(2);
    h
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(3);
}

fn has_button(h: &Harness<'_, AtlasUi>, label: &str) -> bool {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .is_some()
}

fn steps(h: &Harness<'_, AtlasUi>, function: &FunctionId) -> Steps {
    let a = &h.state().atlas;
    a.steps(a.revision(), function).expect("the steps")
}

/// The step the card shows, of `function`.
fn shown(h: &Harness<'_, AtlasUi>, function: &FunctionId) -> Option<usize> {
    h.state()
        .sel
        .shown_step
        .as_ref()
        .filter(|(g, _)| g == function)
        .map(|(_, i)| *i)
}

/// The next step, as the card picks it from the steps answered.
fn next(s: &Steps) -> Option<usize> {
    atlas_ui::views::step_model::next_step(s, &Default::default())
}

#[test]
fn one_click_on_the_card_names_the_function_and_moves_on() {
    let mut h = steps_of(passes_second());
    let before = h.state().atlas.revision().0;
    assert!(
        has_button(&h, TAKE),
        "no proposal to accept on the name's card"
    );
    assert_eq!(
        steps(&h, &passes_second()).steps[0].state,
        StepState::Current
    );
    // The row's own button is the list's: clicking it shows the step, and takes nothing.
    button(&mut h, "step name");
    assert_eq!(h.state().atlas.revision().0, before);
    assert_eq!(shown(&h, &passes_second()), Some(0));

    button(&mut h, TAKE);
    // One edit: the function named as ps4libdoc names it.
    assert_eq!(h.state().atlas.revision().0, before + 1);
    let s = steps(&h, &passes_second());
    assert_eq!(s.name, NAME);
    assert_eq!(s.steps[0].state, StepState::Done);
    assert!(
        !has_button(&h, TAKE),
        "the proposal stays after it is taken"
    );
    let named = h
        .state()
        .atlas
        .functions()
        .into_iter()
        .find(|(g, _)| *g == passes_second())
        .map(|(_, n)| n);
    assert_eq!(named.as_deref(), Some(NAME));
    // The card is the next step's.
    assert!(next(&s).is_some_and(|i| i > 0));
    assert_eq!(shown(&h, &passes_second()), next(&s));
    // One undo step: the proposal is back.
    let history = h.state().atlas.history(h.state().atlas.revision());
    assert_eq!(history.map(|x| x.undo.len()).ok(), Some(1));
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert_eq!(h.state().atlas.revision().0, before + 2);
    assert!(
        has_button(&h, TAKE),
        "an undo does not bring the proposal back"
    );
}

#[test]
fn a_function_ps4libdoc_does_not_know_has_no_proposal() {
    let h = steps_of(unknown());
    assert!(has_button(&h, "step name"), "the steps are not drawn");
    assert_eq!(h.query_all_by_label_contains("Accept").count(), 0);
    assert!(h
        .query_all_by_label_contains("No proposal. No name the tool knows hashes to")
        .next()
        .is_some());
    // Control: the function ps4libdoc names, drawn the same way, has it.
    assert!(has_button(&steps_of(passes_second()), TAKE));
}

#[test]
fn a_wrong_name_typed_is_refused_in_the_card_and_the_proposal_fixes_it() {
    let mut h = steps_of(passes_second());
    // ATL-55.12: who proposes it, in words (board Unnamed); the file it is read from is not drawn.
    assert!(has(&h, "a list of known names, checked against the code"));
    assert!(!has(&h, "ps4libdoc: external/ps4libdoc/known-names.json, its list of known names; no firmware dump lists it; it hashes to 1ZoQ5gVVHjk"));
    // A name that does not hash to the NID is refused in the card, and nothing changes.
    let before = h.state().atlas.revision().0;
    h.get_by_role_and_label(Role::TextInput, "name").click();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, "name")
        .type_text(&format!("{NAME}Wrong"));
    h.run_steps(2);
    button(&mut h, "Set the name");
    assert_eq!(h.state().atlas.revision().0, before);
    let refused = h
        .query_all_by_label_contains("\"sceTinyPassesSecondWrong\" hashes to")
        .next()
        .is_some();
    assert!(refused, "the wrong name is not refused in the card");
    // Control: the fix is the proposal, one edit.
    button(&mut h, &format!("Use {NAME}"));
    assert_eq!(h.state().atlas.revision().0, before + 1);
    assert_eq!(steps(&h, &passes_second()).steps[0].state, StepState::Done);
}

#[test]
fn the_card_moves_on_once_the_steps_after_the_edit_answer() {
    const SLOW: Duration = Duration::from_millis(300);
    let (probe, asked) = Probe::new(Fake::tiny(), SLOW);
    let app = AtlasUi::in_background(Box::new(probe), None, atlas_ui::cache::BUDGET);
    let mut h = harness_sized(window(app, passes_second()), TALL);
    support::probe::quiet(&mut h, &asked, SLOW);
    h.state_mut().sel.step = Some(0);
    h.run_steps(2);
    support::probe::quiet(&mut h, &asked, SLOW);
    h.query_all_by_role_and_label(Role::Button, TAKE)
        .next()
        .expect("the proposal on the card")
        .click();
    h.run_steps(2);
    // The steps after the edit are still asked, those before shown as updating (ATL-38): the
    // card waits for them.
    assert!(
        has(&h, atlas_ui::UPDATING),
        "the steps answered within the frame"
    );
    assert_eq!(h.state().sel.step, Some(0));
    support::probe::quiet(&mut h, &asked, SLOW);
    let s = steps(&h, &passes_second());
    assert_eq!(s.steps[0].state, StepState::Done);
    assert_eq!(h.state().sel.step, None, "the jump is let go of");
    assert_eq!(shown(&h, &passes_second()), next(&s));
    assert!(shown(&h, &passes_second()).is_some_and(|i| i > 0));
}

/// With the pointer, not the accessibility tree: a press on a row of the list shows its step and
/// takes nothing; a press on the card's button takes.
#[test]
fn a_press_on_a_row_shows_its_step_and_a_press_on_the_card_takes() {
    let mut h = steps_of(passes_second());
    let before = h.state().atlas.revision().0;
    let row = h.get_by_role_and_label(Role::Button, "step returns").rect();
    support::press_at(&mut h, row.left_center() + egui::vec2(20.0, 0.0));
    assert_eq!(h.state().sel.step, Some(1));
    assert_eq!(h.state().atlas.revision().0, before);
    // Control: the name's card again, and its button pressed.
    let row = h.get_by_role_and_label(Role::Button, "step name").rect();
    support::press_at(&mut h, row.left_center() + egui::vec2(20.0, 0.0));
    let take = h.get_by_role_and_label(Role::Button, TAKE).rect();
    support::press_at(&mut h, take.center());
    h.run_steps(2);
    assert_eq!(h.state().atlas.revision().0, before + 1);
    assert!(!has_button(&h, TAKE));
}

/// ATL-65, decision-20: sceTinyLoneA, which only tiny's synthetic sce_symbols list names.
fn lone() -> FunctionId {
    f("InSuHaB0TEk")
}

#[test]
fn a_name_only_sce_symbols_gives_is_proposed_with_its_commit_and_taken_in_one_click() {
    let mut h = steps_of(lone());
    // Board Unnamed: the name, why, and who says so: the list at its commit, and the hash.
    assert!(has(&h, "sce_symbols at 5ce500000000, its hash is this NID"));
    assert!(h
        .query_all_by_label_contains(
            "The console knows it only by a code, InSuHaB0TEk. sce_symbols, a list of names, gives \
             it, and it hashes to the code."
        )
        .next()
        .is_some());
    let before = h.state().atlas.revision().0;
    button(&mut h, "Accept sceTinyLoneA");
    assert_eq!(h.state().atlas.revision().0, before + 1);
    let s = steps(&h, &lone());
    assert_eq!(s.name, "sceTinyLoneA");
    assert_eq!(s.steps[0].state, StepState::Done);
    // Control: a function no list names is drawn with no proposal and no list's words.
    let other = steps_of(unknown());
    assert!(!has(&other, "sce_symbols at"));
    assert_eq!(other.query_all_by_label_contains("Accept").count(), 0);
}
