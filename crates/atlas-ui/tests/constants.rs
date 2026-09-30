//! ATL-2.6: the constants over atlas-fake's recording of atlas-app over tiny.c (ATL-5.10b), by
//! accessibility label. Sets listed by what they are bound to; each value with its source, from a
//! FreeBSD header by prefix or a person's; the gaps from what callers pass; binding and unbinding;
//! the kind; a set made and removed; and an argument's values row in the function view, its set
//! opened or a set bound from the ones proposed. Every check is paired with a control.

mod support;

use atlas_api::{ConstantRow, FunctionId};
use atlas_fake::{Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_of, harness_sized, has, shot};

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

/// The function whose argument the set is bound to: sceTinyTakesMode.
fn takes_mode(r: &Recording) -> FunctionId {
    r.arg_values[0].function.clone()
}

fn open(r: Recording, tab: Tab) -> Harness<'static, AtlasUi> {
    open_sized(r, tab, support::SIZE)
}

/// A taller harness draws a step's source form whole.
fn open_sized(r: Recording, tab: Tab, size: (f32, f32)) -> Harness<'static, AtlasUi> {
    let function = takes_mode(&r);
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.dock = egui_dock::DockState::new(vec![tab]);
    app.sel.function = Some(function);
    let mut h = harness_sized(app, size);
    h.run_steps(2);
    h
}

fn click(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .click();
    h.run_steps(3);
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

fn contains(h: &Harness<'_, AtlasUi>, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(2);
}

fn revision(h: &Harness<'_, AtlasUi>) -> u64 {
    h.state().atlas.revision().0
}

fn status(h: &Harness<'_, AtlasUi>) -> Option<String> {
    h.state().status.clone()
}

#[test]
fn the_sets_are_listed_by_what_they_are_bound_to() {
    let mut h = open(tiny(), Tab::Constants);
    for group in [
        "BOUND TO A TYPE",
        "BOUND TO A PARAMETER OR A FIELD",
        "BOUND TO NOTHING YET",
        "PROPOSED",
    ] {
        assert!(has(&h, group), "no group {group}");
    }
    assert!(has(&h, "clockid"));
    assert!(has(&h, "FreeBSD + yours"));
    assert!(!has(&h, "no set"));
    shot(&mut h, "constants");
    // Control: an argument callers pass constants to with no set is proposed, and has no steps.
    let mut r = tiny();
    let argument = (takes_mode(&r), 0);
    let proposed = r.constants[0]
        .groups
        .iter_mut()
        .find(|g| g.id == "proposed")
        .expect("a proposed group");
    proposed.rows.push(ConstantRow {
        name: "sceTinyTakesMode · arg 0".into(),
        sub: "callers pass 15, 99; no set names them".into(),
        badge: "no set".into(),
        values: 2,
        argument: Some(argument),
    });
    let mut h = open(r, Tab::Constants);
    assert!(has(&h, "no set"));
    click(&mut h, "sceTinyTakesMode · arg 0");
    assert!(has(&h, "no set: no steps"));
}

#[test]
fn each_value_has_its_source_and_a_gap_is_what_callers_pass_unnamed() {
    let h = open(tiny(), Tab::Constants);
    assert!(has(&h, "CLOCK_REALTIME"));
    assert!(has(&h, "FreeBSD 11 @ 5ed7eb0d97ba sys/sys/time.h:384"));
    assert!(has(&h, "SCE_CLOCK_EXAMPLE"));
    assert!(has(&h, "a person's: value: reading libSceTiny.sprx 0x0"));
    assert!(has(&h, "no name"), "the gap 99 is not shown");
    assert!(has(&h, "1 site(s): sceTinyTakesMode"));
    assert!(has(&h, "sceTinyTakesMode(CLOCK_PROCESS_CPUTIME_ID, …);"));
    // Control: a set whose callers pass nothing it lacks shows no gap.
    let mut r = tiny();
    r.constant_sets[0].gaps.clear();
    let h = open(r, Tab::Constants);
    assert!(has(&h, "CLOCK_REALTIME"));
    assert!(!has(&h, "no name"));
}

#[test]
fn values_come_from_a_freebsd_header_by_prefix() {
    // tiny.c's parameter is named mode, which proposes no header: the headers a parameter named
    // clock_id proposes, planted.
    let mut r = tiny();
    r.headers[0].1 = vec![atlas_api::HeaderProposal {
        header: "sys/sys/time.h".into(),
        prefix: "CLOCK_".into(),
        defines: 14,
    }];
    let mut h = open(r, Tab::Constants);
    click(&mut h, "values");
    button(&mut h, "What it yields");
    assert!(
        contains(&h, "14 #defines at sys/sys/time.h:384–401"),
        "the family's yield is not shown"
    );
    assert!(contains(&h, "they cover 15"));
    assert!(contains(&h, "not 99"));
    button(&mut h, "Propose headers");
    assert!(has_button(&h, "sys/sys/time.h — CLOCK_* (14)"));
    shot(&mut h, "constants-values");
    let before = revision(&h);
    button(&mut h, "Set the values");
    assert_eq!(revision(&h), before + 1);
    assert_eq!(
        status(&h).as_deref(),
        Some("clockid takes CLOCK_* from FreeBSD 11 sys/sys/time.h")
    );
    // Control: a prefix that matches nothing is refused under the form and changes nothing.
    let mut h = open(tiny(), Tab::Constants);
    click(&mut h, "values");
    type_into(&mut h, "prefix", "CLOCK_NOSUCH_");
    button(&mut h, "Set the values");
    assert_eq!(revision(&h), before);
    assert!(contains(
        &h,
        "prefix: constants[0].from: prefix-matches-nothing"
    ));
}

#[test]
fn a_person_s_value_is_added_with_its_source_and_removed() {
    let mut h = open(tiny(), Tab::Constants);
    click(&mut h, "values");
    click(&mut h, "My own values");
    assert!(has_button(&h, "Remove 16"));
    let before = revision(&h);
    type_into(&mut h, "value", "16");
    type_into(&mut h, "value's name", "SCE_CLOCK_EXAMPLE");
    button(&mut h, "Add the value");
    assert_eq!(revision(&h), before + 1);
    assert_eq!(
        status(&h).as_deref(),
        Some("clockid: SCE_CLOCK_EXAMPLE = 16")
    );
    button(&mut h, "Remove 16");
    assert_eq!(revision(&h), before + 2);
    assert_eq!(status(&h).as_deref(), Some("clockid: 16 named no more"));
    assert!(
        !has_button(&h, "Remove 16"),
        "the value removed is still shown"
    );
    // Control: a value that is no number is refused before anything is sent.
    let mut h = open(tiny(), Tab::Constants);
    click(&mut h, "values");
    click(&mut h, "My own values");
    type_into(&mut h, "value", "sixteen");
    button(&mut h, "Add the value");
    assert_eq!(revision(&h), before);
    assert!(has(&h, "value: a number, 16 or 0x10"));
}

#[test]
fn a_set_is_bound_to_a_type_with_its_source_and_unbound_from_a_parameter() {
    let mut h = open_sized(tiny(), Tab::Constants, (1440.0, 1900.0));
    click(&mut h, "bind");
    let before = revision(&h);
    // Control first: nothing typed binds nothing.
    button(&mut h, "Bind");
    assert_eq!(revision(&h), before);
    assert!(has(&h, "a type, or a function's argument or return"));
    type_into(&mut h, "type", "clockid_t");
    // The source: the one form for the set's binding (ATL-2.9), FreeBSD's #define picked.
    button(&mut h, "change: the source");
    assert!(has(&h, "How do you know?"), "change opens no source form");
    button(&mut h, "FreeBSD");
    // The form's choice, drawn after the set's own row of that name.
    h.query_all_by_role_and_label(Role::Button, "CLOCK_PROCESS_CPUTIME_ID")
        .last()
        .expect("the #define offered")
        .click();
    h.run_steps(3);
    assert!(
        has(&h, "✓ cites FreeBSD 5ed7eb0d97ba time.h:401"),
        "the pick is not checked as the fixtures check it"
    );
    shot(&mut h, "constants-binding-source");
    button(&mut h, "Bind");
    assert_eq!(revision(&h), before + 1);
    assert_eq!(
        status(&h).as_deref(),
        Some("clockid bound to the type clockid_t")
    );
    button(&mut h, "Unbind sceTinyTakesMode arg 0");
    assert_eq!(revision(&h), before + 2);
    assert_eq!(
        status(&h).as_deref(),
        Some("clockid unbound from sceTinyTakesMode argument 0")
    );
    assert!(!has_button(&h, "Unbind sceTinyTakesMode arg 0"));
}

#[test]
fn the_kind_is_chosen_and_a_set_removed_only_when_confirmed() {
    let mut h = open(tiny(), Tab::Constants);
    click(&mut h, "kind");
    let before = revision(&h);
    click(&mut h, "flags");
    assert_eq!(revision(&h), before + 1);
    assert_eq!(status(&h).as_deref(), Some("clockid is flags"));
    click(&mut h, "name");
    button(&mut h, "Remove the set…");
    assert!(has(&h, "Remove clockid and its bindings?"));
    // Control: Cancel removes nothing.
    button(&mut h, "Cancel");
    assert!(!has(&h, "Remove clockid and its bindings?"));
    assert_eq!(revision(&h), before + 1);
    button(&mut h, "Remove the set…");
    button(&mut h, "Remove");
    assert_eq!(revision(&h), before + 2);
    assert_eq!(
        status(&h).as_deref(),
        Some("clockid removed, with its bindings")
    );
    assert!(!has(&h, "clockid"), "the set removed is still listed");
}

#[test]
fn a_new_set_is_made_by_its_name() {
    let mut h = open(tiny(), Tab::Constants);
    button(&mut h, "A new set…");
    type_into(&mut h, "the set's name", "atlas_set");
    let before = revision(&h);
    button(&mut h, "Make the set");
    assert_eq!(revision(&h), before + 1);
    assert_eq!(status(&h).as_deref(), Some("a new set atlas_set (enum)"));
    // Control: a name with no recorded answer makes nothing.
    let mut h = open(tiny(), Tab::Constants);
    button(&mut h, "A new set…");
    type_into(&mut h, "the set's name", "other");
    button(&mut h, "Make the set");
    assert_eq!(revision(&h), before);
    assert!(status(&h).is_some_and(|s| s.starts_with("not found")));
}

#[test]
fn an_argument_s_values_row_shows_its_set_and_opens_it() {
    let mut app = AtlasUi::new(Box::new(Fake::new(tiny())));
    app.sel.function = Some(takes_mode(&tiny()));
    app.dock = egui_dock::DockState::new(vec![Tab::Steps, Tab::Constants]);
    let mut h = harness_sized(app, (1440.0, 1900.0));
    // In the argument's own step, and not in another.
    click(&mut h, "step name");
    assert!(
        !has(&h, "arg 0 values"),
        "the values row is outside its argument's step"
    );
    click(&mut h, "step arg 0");
    assert!(has(&h, "arg 0 values"));
    assert!(has(
        &h,
        "clockid · its own · 15 names · callers pass 15, 99"
    ));
    assert!(has(&h, "not named: 99 — each stays a number in the C"));
    shot(&mut h, "values-row");
    button(&mut h, "Open the set clockid");
    assert_eq!(h.state().sel.set.as_deref(), Some("clockid"));
    assert!(has(&h, "CLOCK_REALTIME"), "the set did not open");
    // Control: a function with no argument values draws no row.
    let mut app = AtlasUi::new(Box::new(Fake::new(tiny())));
    app.dock = egui_dock::DockState::new(vec![Tab::Steps]);
    let h = harness_of(app);
    assert!(!has(&h, "arg 0 values"));
}

#[test]
fn an_argument_with_no_set_binds_one_of_those_proposed() {
    let mut r = tiny();
    // As before the binding: no set, what callers pass, the set covering it proposed (planted
    // by the test from the recorded row).
    r.arg_values[0].set = None;
    r.arg_values[0].via = None;
    let mut h = open_sized(r.clone(), Tab::Steps, (1440.0, 1900.0));
    click(&mut h, "step arg 0");
    assert!(has(&h, "none · callers pass 15, 99"));
    let before = revision(&h);
    button(&mut h, "Bind clockid — covers 1 of 2");
    button(&mut h, "Bind clockid to arg 0");
    assert_eq!(revision(&h), before + 1);
    assert_eq!(
        status(&h).as_deref(),
        Some("clockid bound to sceTinyTakesMode argument 0")
    );
    // Control: with none proposed, it says so and offers none.
    r.arg_values[0].proposals.clear();
    let mut h = open(r, Tab::Steps);
    click(&mut h, "step arg 0");
    assert!(has(&h, "no set yet: make one in the Constants view"));
    assert!(!has_button(&h, "Bind clockid — covers 1 of 2"));
}
