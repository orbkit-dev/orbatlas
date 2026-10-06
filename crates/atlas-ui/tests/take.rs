//! ATL-22: a step whose value has a best proposal is taken from its row in the Steps list, over
//! atlas-fake's recording of atlas-app over tiny.c, by accessibility label: one click on
//! `step name: Take sceTinyPassesSecond` names the function as ps4libdoc does, in one edit and one
//! undo step, and the selection moves to the next open step, also when the steps after the edit
//! are Loading. The name step's Fill in offers the same Take and its field opens prefilled; a
//! name that does not hash to the NID is refused at the field. Every check with its control.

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
const TAKE_ROW: &str = "step name: Take sceTinyPassesSecond";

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
    app.dock = egui_dock::DockState::new(vec![Tab::Steps]);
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

/// The first open step after `after`, as the steps answer it: what the selection should be.
fn next_open(s: &Steps, after: usize) -> Option<usize> {
    s.steps
        .iter()
        .enumerate()
        .find(|(i, x)| {
            *i > after
                && matches!(
                    x.state,
                    StepState::Current | StepState::Todo | StepState::Unsourced
                )
        })
        .map(|(i, _)| i)
}

#[test]
fn one_click_on_take_in_steps_names_the_function_and_moves_on() {
    let mut h = steps_of(passes_second());
    let before = h.state().atlas.revision().0;
    assert!(has_button(&h, TAKE_ROW), "no Take on the name step's row");
    assert_eq!(
        steps(&h, &passes_second()).steps[0].state,
        StepState::Current
    );
    // The row's own button is still the row's: clicking it selects the step, and takes nothing.
    button(&mut h, "step name");
    assert_eq!(h.state().atlas.revision().0, before);
    assert_eq!(h.state().sel.step, Some(0));

    button(&mut h, TAKE_ROW);
    // One edit: the function named as ps4libdoc names it.
    assert_eq!(h.state().atlas.revision().0, before + 1);
    let s = steps(&h, &passes_second());
    assert_eq!(s.name, NAME);
    assert_eq!(s.steps[0].state, StepState::Done);
    assert!(!has_button(&h, TAKE_ROW), "Take stays after it is taken");
    let named = h
        .state()
        .atlas
        .functions()
        .into_iter()
        .find(|(g, _)| *g == passes_second())
        .map(|(_, n)| n);
    assert_eq!(named.as_deref(), Some(NAME));
    // The selection is the next open step.
    let next = next_open(&s, 0).expect("an open step after the name");
    assert_eq!(h.state().sel.step, Some(next));
    // One undo step: Take is back.
    let history = h.state().atlas.history(h.state().atlas.revision());
    assert_eq!(history.map(|x| x.undo.len()).ok(), Some(1));
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert_eq!(h.state().atlas.revision().0, before + 2);
    assert!(has_button(&h, TAKE_ROW), "an undo does not bring Take back");
}

#[test]
fn a_function_ps4libdoc_does_not_know_has_no_take() {
    let h = steps_of(unknown());
    assert!(has_button(&h, "step name"), "the steps are not drawn");
    assert_eq!(h.query_all_by_label_contains("Take").count(), 0);
    // Control: the function ps4libdoc names, drawn the same way, has it.
    assert!(has_button(&steps_of(passes_second()), TAKE_ROW));
}

#[test]
fn the_name_step_s_fill_in_takes_it_too_and_refuses_a_wrong_name_at_the_field() {
    let mut h = steps_of(passes_second());
    button(&mut h, "step name");
    button(&mut h, "Fill in");
    assert!(
        has_button(&h, &format!("Take {NAME}")),
        "no Take in Fill in"
    );
    assert!(has(&h, "ps4libdoc: external/ps4libdoc/known-names.json, its list of known names; no firmware dump lists it; it hashes to 1ZoQ5gVVHjk"));
    // Control: its field is not open until asked for, so it takes no other field's place.
    assert!(h
        .query_all_by_role_and_label(Role::TextInput, "name")
        .next()
        .is_none());
    // Opened, it is prefilled with the proposal.
    button(&mut h, "change name");
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, "name")
            .value()
            .as_deref(),
        Some(NAME)
    );
    // A name that does not hash to the NID is refused at the field, and nothing changes.
    let before = h.state().atlas.revision().0;
    h.get_by_role_and_label(Role::TextInput, "name").click();
    h.run_steps(1);
    h.key_press(Key::End);
    h.get_by_role_and_label(Role::TextInput, "name")
        .type_text("Wrong");
    h.run_steps(2);
    button(&mut h, "Set name");
    assert_eq!(h.state().atlas.revision().0, before);
    let refused = h
        .query_all_by_label_contains("× name: \"sceTinyPassesSecondWrong\" hashes to")
        .next()
        .is_some();
    assert!(refused, "the wrong name is not refused at the field");
    // Control: Take in Fill in is the right name, one edit.
    button(&mut h, &format!("Take {NAME}"));
    assert_eq!(h.state().atlas.revision().0, before + 1);
    assert_eq!(steps(&h, &passes_second()).steps[0].state, StepState::Done);
}

#[test]
fn the_selection_moves_on_once_the_steps_after_the_edit_answer() {
    const SLOW: Duration = Duration::from_millis(300);
    let (probe, asked) = Probe::new(Fake::tiny(), SLOW);
    let app = AtlasUi::in_background(Box::new(probe), None, atlas_ui::cache::BUDGET);
    let mut h = harness_sized(window(app, passes_second()), TALL);
    support::probe::quiet(&mut h, &asked, SLOW);
    h.state_mut().sel.step = Some(0);
    h.run_steps(2);
    support::probe::quiet(&mut h, &asked, SLOW);
    h.query_all_by_role_and_label(Role::Button, TAKE_ROW)
        .next()
        .expect("Take on the row")
        .click();
    h.run_steps(2);
    // The steps after the edit are still asked, those before shown as updating (ATL-38): the
    // selection waits for them.
    assert!(
        has(&h, atlas_ui::UPDATING),
        "the steps answered within the frame"
    );
    assert_eq!(h.state().sel.step, Some(0));
    support::probe::quiet(&mut h, &asked, SLOW);
    let s = steps(&h, &passes_second());
    assert_eq!(s.steps[0].state, StepState::Done);
    assert_eq!(h.state().sel.step, next_open(&s, 0));
    assert!(h.state().sel.step.is_some_and(|i| i > 0));
}

/// With the pointer, not the accessibility tree: Take on the row is its own button, which the
/// row's does not cover; a press on the row's text beside it selects the step and takes nothing.
#[test]
fn a_press_on_take_takes_and_a_press_on_the_row_beside_it_selects() {
    let mut h = steps_of(passes_second());
    let before = h.state().atlas.revision().0;
    let take = h.get_by_role_and_label(Role::Button, TAKE_ROW).rect();
    let row = h.get_by_role_and_label(Role::Button, "step name").rect();
    assert!(
        row.max.x < take.min.x,
        "the row's button {row:?} covers Take {take:?}"
    );
    // Control: a press on the row selects it, no edit.
    h.state_mut().sel.step = Some(3);
    support::press_at(&mut h, row.left_center() + egui::vec2(20.0, 0.0));
    assert_eq!(h.state().sel.step, Some(0));
    assert_eq!(h.state().atlas.revision().0, before);
    support::press_at(&mut h, take.center());
    h.run_steps(2);
    assert_eq!(h.state().atlas.revision().0, before + 1);
    assert!(!has_button(&h, TAKE_ROW));
}
