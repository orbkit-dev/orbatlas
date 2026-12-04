//! ATL-55.9, boards `Constants` and `Family`: the Constants workspace over atlas-fake's recording
//! of atlas-app over tiny.c, by accessibility label. The queue holds the arguments callers pass
//! numbers to, your move or ready, and the families of names; an argument is what callers pass,
//! the header fragment and its call sites, and its steps: the names, where they apply, each value
//! with no name, ready. A new family is the panel in the evidence's place, no dialog. Every check
//! is paired with a control.

mod support;

use atlas_api::Edit;
use atlas_fake::{Fake, Recording};
use atlas_ui::blocks::step_card;
use atlas_ui::views::constants::{FAMILIES, MY_OWN, NEW_FAMILY, REMOVE, REMOVE_IT, SEARCH};
use atlas_ui::views::family_panel::{FROM_FREEBSD, USE_IT, YOUR_OWN};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has};

const SIZE: (f32, f32) = (1440.0, 1400.0);
const CLOCK: &str = "clock_gettime · argument 1";
const MODE: &str = "sceTinyTakesMode · argument 1";

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

fn open(r: Recording) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::Constants);
    let mut h = harness_sized(app, SIZE);
    h.run_steps(4);
    h
}

/// The argument `label` worked on: the queue opened, its row clicked.
fn at(h: &mut Harness<'_, AtlasUi>, label: &str) {
    if !h.state().queue.open {
        h.state_mut().queue.turn(true);
        h.run_steps(3);
    }
    button(h, label);
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(4);
}

/// The first node labelled `label` clicked: a pick of the panel's.
fn pick(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?}"))
        .click();
    h.run_steps(4);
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
    h.run_steps(4);
}

fn revision(h: &Harness<'_, AtlasUi>) -> u64 {
    h.state().atlas.revision().0
}

fn card(q: &str) -> String {
    step_card::label(q)
}

/// The queue holds every argument callers pass numbers to, your move or ready, each row saying
/// what is left of it, and the families under them; a search finds by function, type or family.
/// The control: a search nothing matches shows no row.
#[test]
fn the_queue_is_one_row_per_argument_grouped_and_searched() {
    let mut h = open(tiny());
    h.state_mut().queue.turn(true);
    h.run_steps(3);
    for group in ["Your move", "Ready", FAMILIES] {
        assert!(has(&h, group), "no group {group}");
    }
    assert!(has(&h, "values 0, 4, 12, 19 have no names"));
    assert!(has(&h, "names come from clockid · 99 has no name"));
    assert!(has(&h, NEW_FAMILY));
    type_into(&mut h, SEARCH, "takesmode");
    assert!(has(&h, MODE) && !has(&h, CLOCK));
    type_into(&mut h, SEARCH, "nothing like it");
    assert!(!has(&h, MODE) && !has(&h, CLOCK), "control");
}

/// An argument's material is what callers pass: each value, its call sites, its name; the step's
/// values outlined; how they mix, where the names apply. The control: before a family, nothing
/// names a value.
#[test]
fn an_argument_is_what_callers_pass() {
    let h = open(tiny());
    assert!(contains(
        &h,
        "clock_gettime · argument 1 · clockid_t clock_id"
    ));
    assert_eq!(
        Some("2 · no name · ".to_string()),
        h.query_all_by_label("field 0")
            .next()
            .and_then(|n| n.value())
    );
    assert!(has(&h, "Outlined: the values this step names."));
    assert!(has(&h, "one value at a time, never combined"));
    assert!(has(&h, "nothing yet"), "control: no names apply yet");
}

/// The names step proposes FreeBSD's family, says what it names of the values and how the call
/// sites would read; its button makes the family for this argument in one edit. The control:
/// with no answer recorded for it, it is refused in the card and nothing changes.
#[test]
fn the_names_step_takes_freebsd_s_family_in_one_edit() {
    let q = "What are these values called?";
    let mut h = open(tiny());
    assert!(has(&h, &card(q)));
    assert!(has(&h, "proposed: CLOCK_* from FreeBSD's sys/sys/time.h"));
    assert!(contains(
        &h,
        "this family names 3 of the 4 values callers pass: 0, 4 and 12"
    ));
    assert!(contains(&h, "clock_gettime(CLOCK_MONOTONIC, …);"));
    assert!(contains(&h, "FreeBSD's names come with <sys/time.h>"));
    let before = revision(&h);
    button(&mut h, "Use CLOCK_*");
    assert_eq!(before + 1, revision(&h));
    let mut r = tiny();
    r.commands.retain(
        |(e, _)| !matches!(e, Edit::ConstantMake { set, bind: Some(_), .. } if set == "clockid_t"),
    );
    let mut h = open(r);
    button(&mut h, "Use CLOCK_*");
    assert_eq!(before, revision(&h), "control");
    assert!(contains(&h, "was not recorded"));
}

/// The names step's secondary opens a new family in the floating window, no dialog: names of
/// one's own, or a header to pick, what it names of the values shown and a value no name covers
/// said so; Use this family makes it. The control: a family named as one that exists is refused.
#[test]
fn a_new_family_is_a_floating_panel() {
    let mut h = open(tiny());
    assert!(
        support::floating(&h).is_none(),
        "control: no window before it is asked"
    );
    button(&mut h, MY_OWN);
    assert!(has(&h, YOUR_OWN));
    assert!(h.state().panel_rect().is_some(), "no panel drawn");
    assert!(
        support::in_panel(&h, YOUR_OWN),
        "not in the floating window"
    );
    support::fits(&mut h, "the family panel");
    // ATL-55.14: the family's source panel, in the same window.
    support::source_panel_round_trip(
        &mut h,
        &["change", "say how you know", "change: the source"],
        "source-family",
    );
    button(&mut h, "From a FreeBSD header");
    assert!(has(&h, FROM_FREEBSD));
    assert!(has(&h, "CLOCK_MONOTONIC_FAST"));
    assert!(has(&h, "no name in this header"));
    let before = revision(&h);
    button(&mut h, USE_IT);
    assert_eq!(before + 1, revision(&h));
    assert!(h.state().panel_rect().is_none(), "closed once made");
    let mut h = open(tiny());
    button(&mut h, MY_OWN);
    button(&mut h, "From a FreeBSD header");
    button(&mut h, "Cancel");
    assert_eq!(before, revision(&h), "control");
    assert!(h.state().panel_rect().is_none(), "closed, nothing made");
}

/// A family bound and a value it does not name: where the names apply needs no answer (a plain
/// int), the value is asked a name of one's own, its #define shown before it is taken. The
/// control: left a number, it is the viewer's own and the argument is ready.
#[test]
fn a_value_with_no_name_is_named_or_left_a_number() {
    let mut h = open(tiny());
    at(&mut h, MODE);
    let q = "99 has no name";
    assert!(has(&h, &card(q)));
    type_into(&mut h, step_card::OWN, "SCE_TINY_MODE_99");
    // ATL-55.14: the card's source panel, in the evidence column.
    support::source_panel_round_trip(
        &mut h,
        &["change", "say how you know", "change: the source"],
        "source-constants-card",
    );
    assert!(contains(&h, "#define SCE_TINY_MODE_99 99"));
    let before = revision(&h);
    button(&mut h, "Call it SCE_TINY_MODE_99");
    assert_eq!(before + 1, revision(&h));
    let mut h = open(tiny());
    at(&mut h, MODE);
    button(&mut h, "Leave it a number");
    assert_eq!(before, revision(&h), "control: nothing changes");
    assert!(has(&h, &card("sceTinyTakesMode · argument 1 is ready")));
    assert!(h
        .state()
        .own
        .skipped
        .iter()
        .any(|k| k.ends_with(":value:99")));
}

/// A family opened shows its values; removing it asks a small confirmation, and one edit. The
/// control: Cancel removes nothing.
#[test]
fn a_family_is_removed_after_a_small_confirmation() {
    let mut h = open(tiny());
    at(&mut h, "clockid");
    assert!(h
        .query_all_by_label("field 15")
        .next()
        .and_then(|n| n.value())
        .is_some_and(|v| v.contains("CLOCK_PROCESS_CPUTIME_ID")));
    let before = revision(&h);
    button(&mut h, REMOVE);
    assert!(contains(
        &h,
        "Remove clockid and every place its names apply to?"
    ));
    button(&mut h, "Cancel");
    assert_eq!(before, revision(&h), "control");
    button(&mut h, REMOVE);
    button(&mut h, REMOVE_IT);
    assert_eq!(before + 1, revision(&h));
}

/// A new family for no argument is named and made in the panel, bound to nothing, its base
/// (decision-24) a 32-bit signed integer for values one at a time, unsigned for flags, until
/// typed. The control: the panel asks no argument's values.
#[test]
fn a_new_family_for_no_argument_is_made_bound_to_nothing() {
    use atlas_ui::views::family_panel::{BASE, FLAGS, ONE_AT_A_TIME};
    let mut h = open(tiny());
    h.state_mut().queue.turn(true);
    h.run_steps(3);
    button(&mut h, NEW_FAMILY);
    assert!(has(&h, YOUR_OWN));
    assert!(!has(&h, "From a FreeBSD header"), "control");
    assert_eq!(support::value_of(&h, BASE).as_deref(), Some("int32_t"));
    pick(&mut h, FLAGS);
    assert_eq!(support::value_of(&h, BASE).as_deref(), Some("uint32_t"));
    pick(&mut h, ONE_AT_A_TIME);
    assert_eq!(support::value_of(&h, BASE).as_deref(), Some("int32_t"));
    type_into(&mut h, "family", "atlas_set");
    let before = revision(&h);
    button(&mut h, "Apply");
    assert_eq!(before + 1, revision(&h));
}

/// tiny's sceTinyCanary, whose C passes 0xf to clock_gettime.
fn canary() -> atlas_api::FunctionId {
    atlas_api::FunctionId {
        library: "libSceTiny".into(),
        function: "efz4QBEyqHc".into(),
    }
}

/// ATL-55.9 (board `Menus`): a number passed to an argument is read as the name the family
/// proposed names it by, one edit, or given a name of one's own in the panel, the value its first
/// row. The control: a number passed to no argument Constants lists offers neither.
#[test]
fn a_number_is_read_as_its_name_or_named_from_the_code() {
    use atlas_ui::views::code::{NAME_VALUE, READ_AS};
    let code = |f: atlas_api::FunctionId| {
        let mut app = AtlasUi::new(Box::new(Fake::tiny()));
        app.show_tab(Tab::Code);
        app.sel.function = Some(f);
        let mut h = harness_sized(app, SIZE);
        h.run_steps(4);
        h
    };
    let mut h = code(canary());
    support::right_click(&mut h, "0xf");
    let read = format!("{READ_AS} CLOCK_PROCESS_CPUTIME_ID");
    assert!(has(&h, &read), "no {read:?}");
    let before = revision(&h);
    button(&mut h, &read);
    assert_eq!(before + 1, revision(&h), "not taken");
    let mut h = code(canary());
    support::right_click(&mut h, "0xf");
    button(&mut h, NAME_VALUE);
    h.run_steps(4);
    assert_eq!(
        h.state().workspace,
        atlas_ui::workspace::Workspace::Constants
    );
    assert!(has(&h, YOUR_OWN), "the panel is not open");
    assert_eq!(
        h.query_all_by_role_and_label(Role::TextInput, "value 1")
            .next()
            .and_then(|n| n.value())
            .as_deref(),
        Some("15")
    );
    // Control: fn_ba0 stores 7 in a global, passing it to no function.
    let mut h = code(atlas_api::FunctionId {
        library: "libSceTiny".into(),
        function: "fn_ba0".into(),
    });
    support::right_click(&mut h, "7");
    assert!(h.query_all_by_label_contains(READ_AS).next().is_none());
    assert!(!has(&h, NAME_VALUE));
}

/// decision-19: the result is what the header writes. An argument a family names shows, after its
/// declaration, the family's `#include` and the person's names as `#define`s, each with its
/// source, as the generator writes them. The control: an argument no family names yet shows no
/// `#include`, only what taking one would add.
#[test]
fn the_result_shows_what_the_header_writes() {
    let mut h = open(tiny());
    at(&mut h, MODE);
    assert!(contains(&h, "#include <sys/time.h>"));
    assert!(contains(
        &h,
        &format!(
            "#define SCE_CLOCK_EXAMPLE 16 /* values[0] -- value: {} */",
            support::reading_label("sceTinyTakesMode")
        )
    ));
    assert!(contains(
        &h,
        "which the header includes; they are not repeated"
    ));
    let h = open(tiny());
    assert!(!contains(&h, "#include <sys/time.h>"), "control");
    assert!(contains(
        &h,
        "which the header includes once the family is taken"
    ));
}

/// decision-24 (owner, 2026-10-14): a family of one's own records its type, changed in its panel:
/// a field, the source its steps offer, Apply, one edit; the header's typedef with it. The
/// controls: a type that is no fixed-width integer is refused under the field and nothing changes.
#[test]
fn a_family_s_type_is_changed_in_its_panel() {
    use atlas_ui::views::base_panel::{CHANGE, TITLE};
    use atlas_ui::views::family_panel::BASE;
    let header = |h: &Harness<'_, AtlasUi>| {
        let a = &h.state().atlas;
        a.constant_set(a.revision(), "libSceTiny", "clockid")
            .expect("the family")
            .header
    };
    let mut h = open(tiny());
    at(&mut h, "clockid");
    assert!(header(&h).contains(&"typedef int32_t clockid;".to_string()));
    assert!(!has(&h, TITLE), "control: no panel before it is asked");
    button(&mut h, CHANGE);
    assert!(has(&h, TITLE));
    assert_eq!(support::value_of(&h, BASE).as_deref(), Some("int32_t"));
    let before = revision(&h);
    type_into(&mut h, BASE, "int");
    button(&mut h, "Apply");
    assert_eq!(before, revision(&h), "control: refused, nothing changes");
    assert!(contains(&h, "a base is a fixed-width integer"));
    type_into(&mut h, BASE, "int64_t");
    button(&mut h, "Apply");
    assert_eq!(before + 1, revision(&h));
    assert!(!has(&h, TITLE), "the panel closes once it is changed");
    let lines = header(&h);
    assert!(
        lines.contains(&"typedef int64_t clockid;".to_string()),
        "{lines:?}"
    );
    assert!(!lines.contains(&"typedef int32_t clockid;".to_string()));
    assert!(contains(&h, "int64_t"), "the card says its type");
}

/// The type panel's source is asked of the family's type, though the form is the binding's: its
/// question names the type and the base typed, never the binding (owner, 2026-10-14). The control:
/// the binding's wording, the form's own title, is what the panel said before.
#[test]
fn the_type_panel_asks_the_source_of_the_type() {
    use atlas_ui::blocks::edit_panel::{CHANGE as CHANGE_SOURCE, SAY_HOW};
    use atlas_ui::views::base_panel::CHANGE;
    let mut h = open(tiny());
    at(&mut h, "clockid");
    button(&mut h, CHANGE);
    let link = [CHANGE_SOURCE, SAY_HOW]
        .into_iter()
        .find(|l| h.query_all_by_label(l).next().is_some())
        .expect("the panel's source row offers to change it");
    pick(&mut h, link);
    support::fits(&mut h, "the type panel's source");
    let panel = support::panel(&h);
    assert!(
        support::has_in(
            &h,
            panel,
            "How do you know the type of the set clockid is int32_t?"
        ),
        "the question names the type and the base"
    );
    assert!(
        !contains(&h, "the binding of the set clockid"),
        "control: the binding's wording is not the type's"
    );
}

/// The family's view of `set` as the fake holds it now.
fn family_now(h: &Harness<'_, AtlasUi>, set: &str) -> Option<atlas_api::ConstantSet> {
    let a = &h.state().atlas;
    a.constant_set(a.revision(), "libSceTiny", set).ok()
}

/// The value 16 of clockid's, named as it is now.
fn sixteen(h: &Harness<'_, AtlasUi>) -> Option<String> {
    family_now(h, typed::SET)?
        .values
        .iter()
        .find(|v| v.value == typed::VALUE)
        .map(|v| v.name.clone())
}

use atlas_fake::typed::in_place as typed;

/// Owner, 2026-10-15 ("names cannot be edited"): a value of one's own is changed in place. Its
/// row clicked opens the family panel in the floating window, its row filled (value, name, its
/// source), and Apply changes it in one edit, which Undo takes back. The controls: a name the
/// family has already is refused at the row as it is typed and Apply waits; a value FreeBSD's
/// header defines opens nothing, and the table says why.
#[test]
fn a_value_of_one_s_own_is_changed_in_place() {
    use atlas_ui::views::constants::{EDIT_A_VALUE, FREEBSD_VALUES};
    use atlas_ui::views::family_panel::{EDIT_VALUE, FIX_ROWS};
    let mut h = open(tiny());
    at(&mut h, typed::SET);
    assert!(has(&h, EDIT_A_VALUE) && has(&h, FREEBSD_VALUES));
    // Control: FreeBSD's CLOCK_REALTIME is that header's.
    pick(&mut h, "field 0");
    assert!(support::floating(&h).is_none(), "control: no panel");
    pick(&mut h, &format!("field {}", typed::VALUE));
    assert!(
        support::in_panel(&h, EDIT_VALUE),
        "not in the floating window"
    );
    assert_eq!(
        support::value_of(&h, "name 1").as_deref(),
        Some("SCE_CLOCK_EXAMPLE")
    );
    assert_eq!(support::value_of(&h, "value 1").as_deref(), Some("16"));
    assert!(
        contains(
            &h,
            &format!(
                "libSceTiny.sprx, {:#x}",
                support::reading_address("sceTinyTakesMode")
            )
        ),
        "its source filled"
    );
    let before = revision(&h);
    type_into(&mut h, "name 1", typed::TAKEN);
    h.run_steps(4);
    assert!(contains(&h, "a name of your own is not one of FreeBSD's"));
    assert!(has(&h, FIX_ROWS), "Apply waits");
    button(&mut h, "Apply");
    assert_eq!(before, revision(&h), "control: nothing changes");
    type_into(&mut h, "name 1", typed::NAME);
    h.run_steps(4);
    button(&mut h, "Apply");
    assert_eq!(before + 1, revision(&h), "one edit");
    assert!(support::floating(&h).is_none(), "closed once changed");
    assert_eq!(sixteen(&h).as_deref(), Some(typed::NAME));
    let against = h.state().atlas.revision();
    h.state_mut()
        .atlas
        .command(atlas_api::Command {
            against,
            edit: Edit::Undo,
        })
        .expect("undone");
    h.run_steps(4);
    assert_eq!(sixteen(&h).as_deref(), Some("SCE_CLOCK_EXAMPLE"), "Undo");
}

/// A row of the family's table is reached from the keyboard: focused, Enter opens the panel.
/// The control: Enter on FreeBSD's row opens nothing.
#[test]
fn a_value_s_row_is_opened_from_the_keyboard() {
    use atlas_ui::views::family_panel::EDIT_VALUE;
    let mut h = open(tiny());
    at(&mut h, typed::SET);
    h.get_by_label("field 0").focus();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(4);
    assert!(support::floating(&h).is_none(), "control");
    h.get_by_label(&format!("field {}", typed::VALUE)).focus();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(4);
    assert!(support::in_panel(&h, EDIT_VALUE));
}

/// decision-24: a family of one's own is renamed in its panel, every place bound or typed as it
/// said to follow; one edit, the family shown under its new name. The control: a name check
/// refuses (a standard type) is refused under the field and nothing changes.
#[test]
fn a_family_is_renamed_in_its_panel() {
    use atlas_ui::views::family_panel::{NEW_NAME, RENAME, RENAME_IT};
    let mut h = open(tiny());
    at(&mut h, typed::SET);
    button(&mut h, RENAME_IT);
    assert!(support::in_panel(&h, RENAME));
    assert_eq!(support::value_of(&h, NEW_NAME).as_deref(), Some(typed::SET));
    assert!(contains(&h, "Follows: sceTinyTakesMode"), "what follows it");
    let before = revision(&h);
    type_into(&mut h, NEW_NAME, typed::TAKEN_TYPE);
    button(&mut h, "Rename it");
    assert_eq!(before, revision(&h), "control: refused");
    assert!(contains(&h, "is a standard type already"));
    type_into(&mut h, NEW_NAME, typed::RENAMED);
    button(&mut h, "Rename it");
    assert_eq!(before + 1, revision(&h));
    assert!(family_now(&h, typed::RENAMED).is_some());
    assert!(family_now(&h, typed::SET).is_none());
    assert!(has(&h, typed::RENAMED), "shown under its new name");
}

/// decision-24: a family is a type, so where its names apply lists what a function returns typed
/// as it, with no binding: a type of its own made from sceTinyTakesPath's return type step. The
/// control: clockid, bound to an argument and typed nowhere, lists no place typed as it.
#[test]
fn where_a_family_applies_lists_what_is_typed_as_it() {
    use atlas_ui::views::constants::TYPED_AS_IT;
    let mut h = open(tiny());
    at(&mut h, typed::SET);
    assert!(!has(&h, TYPED_AS_IT), "control");
    let own = tiny()
        .commands
        .into_iter()
        .find_map(|(e, r)| match (&e, r) {
            (
                Edit::ConstantOwn {
                    set, of: Some(_), ..
                },
                Ok(_),
            ) if set == atlas_fake::typed::own::SET => Some(e),
            _ => None,
        })
        .expect("the type of its own recorded");
    let against = h.state().atlas.revision();
    h.state_mut()
        .atlas
        .command(atlas_api::Command { against, edit: own })
        .expect("made");
    h.state_mut()
        .constants
        .open_family(atlas_fake::typed::own::SET);
    h.run_steps(4);
    assert!(has(&h, TYPED_AS_IT));
    assert!(contains(
        &h,
        &format!("what {} returns", atlas_fake::typed::own::FUNCTION)
    ));
}

/// The evidence badge uses the query's model attribution; authored values remain editable.
#[test]
fn model_constants_show_model_evidence_with_a_person_control() {
    for model in [true, false] {
        let mut r = tiny();
        let set = r
            .constant_sets
            .iter_mut()
            .find(|s| s.name == "clockid")
            .unwrap();
        // Isolate this value so the evidence contains exactly one source badge.
        let mut value = set
            .values
            .iter()
            .find(|v| v.origin == "yours")
            .unwrap()
            .clone();
        if model {
            value.origin = "model".into();
            value.from =
                "a model's: name: model-reading example/model synthetic.sprx 0x10 mov eax, 1"
                    .into();
            value.sources = vec![atlas_api::Source::ModelReading {
                model: "example/model".into(),
                image: "synthetic.sprx".into(),
                at: "0x10".into(),
                insn: "mov eax, 1".into(),
            }];
        }
        assert!(atlas_ui::views::family_panel::FamilyPanel::edit_value(set, &value).is_some());
        let person_attribution = value.from.clone();
        set.values = vec![value];
        // These assertions inspect accessibility labels and need no GPU renderer.
        let mut app = AtlasUi::new(Box::new(Fake::new(r)));
        app.show_tab(Tab::Constants);
        let mut h = Harness::builder()
            .with_size(SIZE)
            .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
        h.run_steps(4);
        at(&mut h, "clockid");
        assert_eq!(has(&h, "model"), model);
        assert_eq!(has(&h, "you"), !model);
        if model {
            for detail in [
                "a model's",
                "example/model",
                "synthetic.sprx",
                "0x10",
                "mov eax, 1",
            ] {
                assert!(contains(&h, detail), "missing {detail}");
            }
            assert!(!contains(&h, "a person's"));
        } else {
            assert!(contains(&h, &person_attribution), "person control");
        }
    }
}
