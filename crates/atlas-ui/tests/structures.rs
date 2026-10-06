//! ATL-42: the Structures view over atlas-fake's recording of atlas-app over tiny.c, by
//! accessibility label. Its two sections, never one: the API structures (names/, measured, in the
//! headers) and this image's structures (annotations/, a reading aid). An image's structure is its
//! field table, its head saying the kind and where it is saved: a field removed is a gap with Make
//! a field here, one edit and one undo step; a name typed twice is refused at its field; a type
//! card's Edit structure and Name it's Edit the structure open the view at it; a dock saved with the
//! Layouts tab opens with Structures. Every check is paired with a control.

mod support;

use atlas_api::{Edit, FunctionId};
use atlas_fake::{typed, Fake, Recording};
use atlas_ui::components::type_card::EDIT_STRUCTURE;
use atlas_ui::views::structures::{API_SECTION, IMAGE_SECTION};
use atlas_ui::{default_layout, AtlasUi, StructureKind, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has, shot, value_of};

const SIZE: (f32, f32) = (1440.0, 1100.0);

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

fn open(r: Recording) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.dock = egui_dock::DockState::new(vec![Tab::Structures]);
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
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

/// The box emptied, `text` typed and Enter pressed, as a person does it.
fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(1);
    h.key_press(Key::Enter);
    h.run_steps(3);
}

fn revision(h: &Harness<'_, AtlasUi>) -> u64 {
    h.state().atlas.revision().0
}

/// tiny's image structure, TinyPair, a local's type: its two fields, no instance.
const PAIR: &str = "TinyPair";

#[test]
fn the_two_kinds_are_two_sections_and_an_image_s_structure_is_its_field_table() {
    let mut h = open(tiny());
    assert!(has(&h, API_SECTION), "no API section");
    assert!(
        has(&h, IMAGE_SECTION),
        "no section of the image's structures"
    );
    assert!(has(&h, "TinyObject"), "no API structure listed");
    // An API structure shown first: its head says what kind it is and where it is saved.
    assert!(has(
        &h,
        "API structure — in the headers · saved in names/ → the headers"
    ));
    click(&mut h, PAIR);
    assert_eq!(StructureKind::Image, h.state().sel.structures);
    assert!(
        has(
            &h,
            "this image's structure — reading aid only · saved in \
             annotations/ps4/11.00/libSceTiny.yaml"
        ),
        "the head says the kind and where it is saved"
    );
    assert_eq!(Some("first".to_string()), value_of(&h, "name +0x0"));
    assert_eq!(Some("second".to_string()), value_of(&h, "name +0x8"));
    assert_eq!(Some("uint64_t".to_string()), value_of(&h, "type +0x8"));
    // Control: the API structure's table is not this one's.
    assert!(!has(
        &h,
        "API structure — in the headers · saved in names/ → the headers"
    ));
    shot(&mut h, "structures");
}

#[test]
fn a_field_removed_is_a_gap_in_one_edit_and_one_undo_step() {
    let mut h = open(tiny());
    click(&mut h, PAIR);
    let before = revision(&h);
    // Control: no gap before.
    assert!(!has(&h, "gap +0x8, 8 bytes"));
    button(&mut h, "Remove +0x8");
    assert_eq!(before + 1, revision(&h), "one edit");
    assert!(has(&h, "gap +0x8, 8 bytes"), "no gap where second was");
    assert!(has_button(&h, "Make a field here +0x8"));
    assert_eq!(None, value_of(&h, "name +0x8"));
    // Make a field here fills + field at… with the gap.
    button(&mut h, "Make a field here +0x8");
    assert_eq!(Some("+0x8".to_string()), value_of(&h, "field at"));
    assert_eq!(Some("8".to_string()), value_of(&h, "field size"));
    // One undo step: the field is back.
    h.state_mut()
        .atlas
        .command(atlas_api::Command {
            against: atlas_api::Revision(before + 1),
            edit: Edit::Undo,
        })
        .expect("undone");
    h.run_steps(3);
    assert_eq!(Some("second".to_string()), value_of(&h, "name +0x8"));
    assert!(!has(&h, "gap +0x8, 8 bytes"));
}

#[test]
fn a_name_typed_twice_is_refused_at_its_field_and_nothing_changes() {
    let mut h = open(tiny());
    click(&mut h, PAIR);
    let before = revision(&h);
    type_into(&mut h, "name +0x8", "first");
    assert_eq!(before, revision(&h), "nothing changed");
    assert!(
        has(&h, "× duplicate: first names two fields"),
        "refused at the field"
    );
    // Control: a name with a recorded answer is taken, one edit.
    type_into(&mut h, "name +0x8", typed::FIELD);
    assert_eq!(before + 1, revision(&h), "{:?}", h.state().status);
    assert!(!has(&h, "× duplicate: first names two fields"));
}

/// sceTinyStoresPair: its C names TinyPair.
fn stores_pair() -> FunctionId {
    tiny()
        .c
        .iter()
        .find(|c| {
            c.lines
                .iter()
                .flat_map(|l| &l.tokens)
                .any(|t| t.text == PAIR)
        })
        .map(|c| c.function.clone())
        .expect("a C naming TinyPair")
}

#[test]
fn a_type_card_s_edit_structure_opens_the_structures_view_at_it() {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.dock = egui_dock::DockState::new(vec![Tab::Code]);
    app.sel.function = Some(stores_pair());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    // Control: no Structures tab yet.
    assert!(h.state().dock.find_tab(&Tab::Structures).is_none());
    h.query_all_by_label(PAIR)
        .next()
        .expect("TinyPair in the C")
        .hover();
    h.run_steps(31);
    button(&mut h, EDIT_STRUCTURE);
    h.run_steps(3);
    assert!(h.state().dock.find_tab(&Tab::Structures).is_some());
    assert_eq!(StructureKind::Image, h.state().sel.structures);
    assert_eq!(Some(PAIR), h.state().sel.image_structure.as_deref());
}

#[test]
fn name_it_s_edit_the_structure_opens_the_structures_view_at_it() {
    use atlas_ui::views::global::{GlobalDialog, EDIT_THE_STRUCTURE};
    let r = tiny();
    let (at, p) = r
        .code_views
        .globals
        .iter()
        .find_map(|(k, p)| Some((k.clone(), p.clone().ok()?)))
        .expect("a global recorded");
    let dialog = |structure: Option<&str>| {
        let mut app = AtlasUi::new(Box::new(Fake::new(r.clone())));
        app.dock = egui_dock::DockState::new(vec![Tab::Code]);
        app.sel.function = Some(at.function.clone());
        let mut p = p.clone();
        p.structure = structure.map(String::from);
        let against = app.atlas.revision();
        let mut h = harness_sized(app, SIZE);
        h.run_steps(2);
        h.state_mut()
            .code
            .open_global(GlobalDialog::new(at.function.clone(), p, against));
        h.run_steps(3);
        h
    };
    // Control: with nothing laid there, no button.
    assert!(!has_button(&dialog(None), EDIT_THE_STRUCTURE));
    let mut h = dialog(Some(PAIR));
    button(&mut h, EDIT_THE_STRUCTURE);
    h.run_steps(3);
    assert!(h.state().dock.find_tab(&Tab::Structures).is_some());
    assert_eq!(Some(PAIR), h.state().sel.image_structure.as_deref());
}

#[test]
fn a_dock_saved_with_the_layouts_tab_opens_with_structures() {
    let saved = ron::to_string(&default_layout())
        .expect("a layout")
        .replace("Structures", "Layouts");
    assert!(saved.contains("Layouts"));
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.dock = egui_dock::DockState::new(vec![Tab::Code]);
    app.restore_layout(&saved).expect("an old layout reads");
    assert!(app.dock.find_tab(&Tab::Structures).is_some());
    // Control: a tab of no name is refused, the layout left as it was.
    let bad = saved.replace("Layouts", "Nonsense");
    assert!(app.restore_layout(&bad).is_err());
}
