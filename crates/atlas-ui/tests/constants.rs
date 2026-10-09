//! ATL-2.6 and ATL-15: the constants over atlas-fake's recording of atlas-app over tiny.c (ATL-5.10b),
//! by accessibility label. One compact row per argument callers pass constants to, filtered and
//! searched; an argument's details with what callers pass and the FreeBSD families proposed; the
//! dialog that makes a set and binds it, from a row, the details, A new set… and the function
//! view's values row; the sets in a section of their own, each value with its source, the gaps,
//! binding and unbinding, the kind, a set removed; and an argument's values row in the function
//! view. Every check is paired with a control.

mod support;

use atlas_api::{BindTarget, FunctionId};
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

const CLOCK: &str = "clock_gettime · argument 1";
const MODE: &str = "sceTinyTakesMode · argument 1";
const MAKE_AND_BIND: &str = "Make, its names applying to the type clockid_t";

fn open(r: Recording, tab: Tab) -> Harness<'static, AtlasUi> {
    open_sized(r, tab, (1440.0, 1200.0))
}

/// A taller harness draws a step's source form whole.
fn open_sized(r: Recording, tab: Tab, size: (f32, f32)) -> Harness<'static, AtlasUi> {
    let function = takes_mode(&r);
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(tab);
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

/// A button, a selectable row or a step by its label: never a chip of the same text.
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

fn count(h: &Harness<'_, AtlasUi>, text: &str) -> usize {
    h.query_all_by_label_contains(text).count()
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

/// What the last edit did, as the confirmation strip says it (ATL-55.3).
fn status(h: &Harness<'_, AtlasUi>) -> Option<String> {
    support::confirmed(h)
}

fn dialog_open(h: &Harness<'_, AtlasUi>) -> bool {
    has(h, "A new family of names") || has(h, "Apply a family of names")
}

/// The set clockid selected in the sets section.
fn the_set(r: Recording) -> Harness<'static, AtlasUi> {
    let mut h = open(r, Tab::Constants);
    button(&mut h, "clockid");
    h
}

/// ATL-55.6, board `Constants`: the queue holds the arguments callers pass numbers to, your move
/// where no family's names apply, ready where one does, each row's note saying where its names
/// come from or could; a search finds by function, type or family. The control: a search nothing
/// matches shows no row.
#[test]
fn the_queue_is_one_row_per_argument_grouped_and_searched() {
    use atlas_ui::views::constants::{FAMILIES, SEARCH};
    let mut h = open(tiny(), Tab::Constants);
    for group in ["Your move", "Ready", FAMILIES] {
        assert!(has(&h, group), "no group {group}");
    }
    assert!(has_button(&h, CLOCK) && has_button(&h, MODE));
    let (clock, mode) = (
        h.get_by_role_and_label(Role::Button, CLOCK).rect(),
        h.get_by_role_and_label(Role::Button, MODE).rect(),
    );
    let ready = h.get_by_label("Ready").rect();
    assert!(clock.top() < ready.top() && ready.top() < mode.top());
    assert!(contains(&h, "names could come from CLOCK_*"), "no proposal");
    assert!(has(&h, "names come from clockid"), "no family applied");
    // What callers pass and 'no set names them' are the details', once, not every row's; the
    // queue's scope says "callers pass" once more.
    assert_eq!(count(&h, "no family names them"), 1);
    assert_eq!(count(&h, "callers pass"), 2);
    shot(&mut h, "constants");
    // Control: with the bound argument shown, nothing says it, so the one before was the details'.
    button(&mut h, MODE);
    assert_eq!(count(&h, "no family names them"), 0);
    assert_eq!(count(&h, "callers pass"), 2, "the details' heading");
    type_into(&mut h, SEARCH, "takesmode");
    assert!(has_button(&h, MODE) && !has_button(&h, CLOCK));
    // Control: a search nothing matches shows none.
    type_into(&mut h, SEARCH, "nothing like it");
    assert!(!has_button(&h, MODE) && !has_button(&h, CLOCK));
}

#[test]
fn an_argument_shows_what_callers_pass_and_the_families_proposed_before_any_set() {
    let mut h = open(tiny(), Tab::Constants);
    button(&mut h, CLOCK);
    assert!(has(&h, "what callers pass"));
    assert!(has(&h, "19"), "a value passed is not shown");
    assert!(has(&h, "sys/sys/time.h CLOCK_*"));
    assert!(has(&h, "14 #defines · covers 0, 4, 12 · no name for 19"));
    assert!(has(&h, "from the parameter's type clockid_t"));
    assert!(
        has(&h, "clockid · names 3 of 4"),
        "the set that exists is not offered"
    );
    assert!(contains(
        &h,
        "proposed: a new family clockid_t of FreeBSD 11 sys/sys/time.h CLOCK_*"
    ));
    shot(&mut h, "constants-argument");
    // Control: an int32_t parameter named mode proposes no family.
    button(&mut h, MODE);
    assert!(has(
        &h,
        "none: the parameter's type and name propose no header's #defines"
    ));
    assert!(!has(&h, "sys/sys/time.h CLOCK_*"));
    assert!(has(&h, "not named: 99 — each stays a number in the C"));
}

#[test]
fn clock_gettime_arg_0_is_bound_to_a_set_from_freebsd_by_mouse_alone() {
    let mut h = open(tiny(), Tab::Constants);
    button(&mut h, CLOCK);
    button(&mut h, "Apply a family of names…");
    assert!(has(&h, "A new family of names"), "no dialog");
    assert!(has(&h, "for clock_gettime argument 1"));
    // Filled with what can be known: the family's preview, a gap marked, and the source it cites.
    assert!(has(&h, "CLOCK_REALTIME") && has(&h, "CLOCK_MONOTONIC_FAST"));
    assert!(has(&h, "19 has no name"));
    assert!(contains(
        &h,
        "freebsd 5ed7eb0d97ba4436218e810f61bd059acba984c2 sys/sys/time.h:384"
    ));
    shot(&mut h, "constants-make-set");
    let before = revision(&h);
    button(&mut h, MAKE_AND_BIND);
    assert_eq!(revision(&h), before + 1);
    assert_eq!(
        status(&h).as_deref(),
        Some("A new family of names, clockid_t")
    );
    assert!(!dialog_open(&h), "the dialog stays open");
    assert!(
        has(&h, "clockid_t · through its type"),
        "the argument is not bound"
    );
    assert!(has(&h, "not named: 19 — each stays a number in the C"));
    assert!(
        has(&h, "CLOCK_MONOTONIC"),
        "a value passed is not named by the set"
    );
    assert!(
        !has_button(&h, "Apply a family of names…"),
        "a bound row still offers a binding"
    );
    // Control: with no answer for the edit the fake refuses it, in the dialog, and binds nothing.
    let mut r = tiny();
    r.commands.retain(
        |(e, _)| !matches!(e, atlas_api::Edit::ConstantMake { set, .. } if set == "clockid_t"),
    );
    let mut h = open(r, Tab::Constants);
    button(&mut h, CLOCK);
    button(&mut h, "Apply a family of names…");
    button(&mut h, MAKE_AND_BIND);
    assert_eq!(revision(&h), before);
    assert!(dialog_open(&h));
    assert!(contains(&h, "was not recorded"));
    assert!(
        contains(&h, "names could come from CLOCK_*"),
        "the row lost its proposal"
    );
}

#[test]
fn made_alone_the_set_is_bound_to_nothing() {
    let mut h = open(tiny(), Tab::Constants);
    button(&mut h, "Apply a family of names…");
    let before = revision(&h);
    button(&mut h, "Make");
    assert_eq!(revision(&h), before + 1);
    assert_eq!(
        status(&h).as_deref(),
        Some("A new family of names, clockid_t")
    );
    // Control: the argument stays unbound, still offered a binding.
    button(&mut h, CLOCK);
    assert!(has_button(&h, "Apply a family of names…"));
}

#[test]
fn the_dialog_closes_on_esc_and_cancel_and_says_a_refusal_at_its_field() {
    let mut h = open(tiny(), Tab::Constants);
    button(&mut h, "Apply a family of names…");
    assert!(dialog_open(&h));
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!dialog_open(&h), "Esc leaves it open");
    button(&mut h, "Apply a family of names…");
    button(&mut h, "Cancel");
    assert!(!dialog_open(&h), "Cancel leaves it open");
    // A name a set has already: refused under the name, nothing made.
    button(&mut h, "Apply a family of names…");
    type_into(&mut h, "the family's name", "clockid");
    let before = revision(&h);
    button(&mut h, MAKE_AND_BIND);
    assert_eq!(revision(&h), before);
    let why = "a family of names is named \"clockid\" already";
    assert!(has(&h, why));
    // Control: the refusal is under its field, the name, not at the foot of the dialog.
    let name = h
        .get_by_role_and_label(Role::TextInput, "the family's name")
        .rect();
    let at = h.get_by_label(why).rect();
    let kind = h.get_by_role_and_label(Role::Button, "flags").rect();
    assert!(name.max.y <= at.min.y && at.max.y <= kind.min.y);
}

#[test]
fn every_unbound_row_opens_the_dialog_filled_with_what_can_be_known() {
    let mut h = open(tiny(), Tab::Constants);
    button(&mut h, "Apply a family of names…");
    // The name from the type, the binding to the type, the best family taken.
    assert!(has_button(&h, MAKE_AND_BIND));
    assert!(has_button(&h, "sys/sys/time.h — CLOCK_* · names 3 of 4"));
    assert!(
        has_button(&h, "clock_gettime's clock_id"),
        "the parameter is no choice"
    );
    // Control: where a set that exists names every value passed, the dialog binds it instead.
    let mut r = tiny();
    r.constant_arguments[0].make.existing = Some("clockid".into());
    r.constant_arguments[0].sets[0].covers = 4;
    let mut h = open(r, Tab::Constants);
    button(&mut h, "Apply a family of names…");
    assert!(has(&h, "Apply a family of names"));
    assert!(has_button(&h, "Apply clockid to the type clockid_t"));
    assert!(!has_button(&h, MAKE_AND_BIND));
    // And where the parameter has no type to bind, the binding is to the parameter.
    let mut r = tiny();
    let m = &mut r.constant_arguments[0].make;
    m.targets.remove(0);
    m.target = Some(m.targets[0].0.clone());
    let mut h = open(r, Tab::Constants);
    button(&mut h, "Apply a family of names…");
    assert!(has_button(
        &h,
        "Make, its names applying to clock_gettime's clock_id"
    ));
}

#[test]
fn a_new_set_sits_at_the_top_of_the_sets_and_is_made_in_the_dialog() {
    let mut h = open(tiny(), Tab::Constants);
    // ATL-55.6: the families are a group of the queue, each saying what its names apply to, and
    // A new family under them.
    let families = h.get_by_label(atlas_ui::views::constants::FAMILIES).rect();
    assert!(
        contains(&h, "names apply to"),
        "no family says what its names apply to"
    );
    let new = h
        .get_by_role_and_label(Role::Button, "A new family of names…")
        .rect();
    assert!(families.max.y <= new.min.y);
    button(&mut h, "A new family of names…");
    assert!(has(&h, "in libSceTiny"));
    type_into(&mut h, "the family's name", "atlas_set");
    button(&mut h, "My own values");
    assert!(!has_button(&h, MAKE_AND_BIND), "no argument to bind to");
    let before = revision(&h);
    button(&mut h, "Make");
    assert_eq!(revision(&h), before + 1);
    assert_eq!(
        status(&h).as_deref(),
        Some("A new family of names, atlas_set")
    );
    assert_eq!(h.state().sel.set.as_deref(), Some("atlas_set"));
    // Control: a name with no recorded answer makes nothing, and says so in the dialog.
    let mut h = open(tiny(), Tab::Constants);
    button(&mut h, "A new family of names…");
    type_into(&mut h, "the family's name", "other");
    button(&mut h, "My own values");
    button(&mut h, "Make");
    assert_eq!(revision(&h), before);
    assert!(contains(&h, "was not recorded"));
}

#[test]
fn each_value_has_its_source_and_a_gap_is_what_callers_pass_unnamed() {
    let h = the_set(tiny());
    assert!(has(&h, "CLOCK_REALTIME"));
    assert!(has(&h, "FreeBSD 11 @ 5ed7eb0d97ba sys/sys/time.h:384"));
    assert!(has(&h, "SCE_CLOCK_EXAMPLE"));
    assert!(has(&h, "a person's: value: reading libSceTiny.sprx 0x0"));
    assert!(has(&h, "has no name"), "the gap 99 is not shown");
    assert!(has(&h, "1 site(s): sceTinyTakesMode"));
    assert!(has(&h, "sceTinyTakesMode(CLOCK_PROCESS_CPUTIME_ID, …);"));
    // Control: a set whose callers pass nothing it lacks shows no gap.
    let mut r = tiny();
    r.constant_sets[0].gaps.clear();
    let h = the_set(r);
    assert!(has(&h, "CLOCK_REALTIME"));
    assert!(!has(&h, "has no name"));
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
    let mut h = the_set(r);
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
        Some("clockid takes CLOCK_* from FreeBSD's sys/sys/time.h")
    );
    // Control: a prefix that matches nothing is refused under the form and changes nothing.
    let mut h = the_set(tiny());
    click(&mut h, "values");
    type_into(&mut h, "prefix", "CLOCK_NOSUCH_");
    button(&mut h, "Set the values");
    assert_eq!(revision(&h), before);
    assert!(contains(
        &h,
        "sys/sys/time.h defines no integer constant named CLOCK_NOSUCH_*"
    ));
}

#[test]
fn a_person_s_value_is_added_with_its_source_and_removed() {
    let mut h = the_set(tiny());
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
        Some("SCE_CLOCK_EXAMPLE = 16, in the family clockid")
    );
    button(&mut h, "Remove 16");
    assert_eq!(revision(&h), before + 2);
    assert_eq!(
        status(&h).as_deref(),
        Some("16 has no name in clockid any more")
    );
    assert!(
        !has_button(&h, "Remove 16"),
        "the value removed is still shown"
    );
    // Control: a value that is no number is refused before anything is sent.
    let mut h = the_set(tiny());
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
    button(&mut h, "clockid");
    click(&mut h, "names apply to");
    let before = revision(&h);
    // Control first: nothing typed binds nothing.
    button(&mut h, "Apply the names");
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
    button(&mut h, "Apply the names");
    assert_eq!(revision(&h), before + 1);
    assert_eq!(
        status(&h).as_deref(),
        Some("clockid's names apply to every clockid_t")
    );
    button(&mut h, "No longer apply to sceTinyTakesMode argument 1");
    assert_eq!(revision(&h), before + 2);
    assert_eq!(
        status(&h).as_deref(),
        Some("clockid's names no longer apply to argument 1")
    );
    assert!(!has_button(
        &h,
        "No longer apply to sceTinyTakesMode argument 1"
    ));
}

#[test]
fn the_kind_is_chosen_and_a_set_removed_only_when_confirmed() {
    let mut h = the_set(tiny());
    click(&mut h, "kind");
    let before = revision(&h);
    click(&mut h, "flags");
    assert_eq!(revision(&h), before + 1);
    assert_eq!(status(&h).as_deref(), Some("clockid is flags"));
    click(&mut h, "name");
    button(&mut h, "Remove the family…");
    let asked = "Remove clockid and every place its names apply to?";
    assert!(has(&h, asked));
    // Control: Cancel removes nothing.
    button(&mut h, "Cancel");
    assert!(!has(&h, asked));
    assert_eq!(revision(&h), before + 1);
    button(&mut h, "Remove the family…");
    button(&mut h, "Remove");
    assert_eq!(revision(&h), before + 2);
    assert_eq!(status(&h).as_deref(), Some("The family clockid removed"));
    assert!(!has(&h, "clockid"), "the set removed is still listed");
}

#[test]
fn an_argument_s_values_row_shows_its_set_and_opens_it() {
    let mut app = AtlasUi::new(Box::new(Fake::new(tiny())));
    app.sel.function = Some(takes_mode(&tiny()));
    app.show_tab(Tab::Steps);
    let mut h = harness_sized(app, (1440.0, 1900.0));
    // In the argument's own step, and not in another.
    click(&mut h, "step name");
    assert!(
        !has(&h, "argument 1 values"),
        "the values row is outside its argument's step"
    );
    click(&mut h, "step argument 1");
    assert!(has(&h, "argument 1 values"));
    assert!(has(
        &h,
        "clockid · its own · 15 names · callers pass 15, 99"
    ));
    assert!(has(&h, "not named: 99 — each stays a number in the C"));
    shot(&mut h, "values-row");
    button(&mut h, "Open the family clockid");
    assert_eq!(h.state().sel.set.as_deref(), Some("clockid"));
    assert!(has(&h, "CLOCK_REALTIME"), "the set did not open");
    // Control: a function with no argument values draws no row.
    let mut app = AtlasUi::new(Box::new(Fake::new(tiny())));
    app.show_tab(Tab::Steps);
    let h = harness_of(app);
    assert!(!has(&h, "argument 1 values"));
}

#[test]
fn an_argument_with_no_set_binds_one_of_those_proposed() {
    let mut r = tiny();
    // As before the binding: no set, what callers pass, the set covering it proposed (planted
    // by the test from the recorded row).
    r.arg_values[0].set = None;
    r.arg_values[0].via = None;
    let mut h = open_sized(r.clone(), Tab::Steps, (1440.0, 1900.0));
    click(&mut h, "step argument 1");
    assert!(has(&h, "none · callers pass 15, 99"));
    let before = revision(&h);
    button(&mut h, "Apply clockid — covers 1 of 2");
    button(&mut h, "Apply clockid to argument 1");
    assert_eq!(revision(&h), before + 1);
    assert_eq!(
        status(&h).as_deref(),
        Some("clockid's names apply to argument 1")
    );
    // Control: with none proposed, it says so and offers none.
    r.arg_values[0].proposals.clear();
    let mut h = open_sized(r, Tab::Steps, (1440.0, 1900.0));
    click(&mut h, "step argument 1");
    assert!(has(&h, "no family of names yet: make one for it"));
    assert!(!has_button(&h, "Apply clockid — covers 1 of 2"));
}

#[test]
fn the_function_view_s_values_row_opens_the_dialog_for_its_argument() {
    let mut r = tiny();
    r.arg_values[0].set = None;
    r.arg_values[0].via = None;
    let mut h = open_sized(r, Tab::Steps, (1440.0, 1900.0));
    click(&mut h, "step argument 1");
    // Control first: no dialog until asked.
    assert!(!dialog_open(&h));
    button(&mut h, "A family of names for it…");
    assert!(has(&h, "A new family of names"));
    assert!(has(&h, "for sceTinyTakesMode argument 1"));
    assert!(has_button(
        &h,
        "Make, its names applying to sceTinyTakesMode argument 1"
    ));
    assert!(
        matches!(
            &tiny().constant_arguments[1].make.target,
            Some(BindTarget::Param { param: 0, .. })
        ),
        "an int32_t parameter is bound by itself, not by its type"
    );
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!dialog_open(&h));
}
