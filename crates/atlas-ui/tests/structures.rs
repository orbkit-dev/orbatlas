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
use atlas_ui::components::field_table::{hints, SPLIT_AT, STRUCTURE_SIZE};
use atlas_ui::components::type_card::EDIT_STRUCTURE;
use atlas_ui::views::structures::{API_SECTION, IMAGE_SECTION};
use atlas_ui::{default_layout, AtlasUi, StructureKind, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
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

/// The box emptied and `text` typed, as a person does it, nothing pressed after it.
fn type_only(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(3);
}

/// The box emptied, `text` typed and Enter pressed, as a person does it.
fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    type_only(h, field, text);
    h.key_press(Key::Enter);
    h.run_steps(3);
}

/// The ⋯ menu of the field at `key` opened and its item `item` clicked.
fn menu(h: &mut Harness<'_, AtlasUi>, key: &str, item: &str) {
    button(h, &format!("actions {key}"));
    button(h, item);
}

/// Whether the box labelled `field` takes typing: a size the type gives is shown, not typed.
fn editable(h: &Harness<'_, AtlasUi>, field: &str) -> bool {
    !h.get_by_role_and_label(Role::TextInput, field)
        .accesskit_node()
        .is_disabled()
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
    assert!(!has(&h, "gap +0x8 · 8 B"));
    menu(&mut h, "+0x8", "Remove +0x8");
    assert_eq!(before + 1, revision(&h), "one edit");
    assert!(has(&h, "gap +0x8 · 8 B"), "no gap where second was");
    assert!(has_button(&h, "Add a field at +0x8"));
    assert_eq!(None, value_of(&h, "name +0x8"));
    // Adding a field opens its row in the table, the gap's offset and size filled.
    assert_eq!(None, value_of(&h, "new field offset"));
    button(&mut h, "Add a field at +0x8");
    assert_eq!(Some("+0x8".to_string()), value_of(&h, "new field offset"));
    assert_eq!(Some("8".to_string()), value_of(&h, "new field size"));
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

/// ATL-44: a field's size follows its type, as the check sizes it: `int` 4, `const char *` 8, shown
/// as it is typed and not typed itself; Enter makes it one edit, the bytes after a gap. The
/// control: before the type changes the size is the field's own, 8.
#[test]
fn a_field_s_size_follows_its_type() {
    let mut h = open(tiny());
    click(&mut h, PAIR);
    assert_eq!(Some("8".to_string()), value_of(&h, "size +0x8"));
    assert!(!editable(&h, "size +0x8"), "uint64_t gives the size");
    type_only(&mut h, "type +0x8", "int");
    assert_eq!(Some("4".to_string()), value_of(&h, "size +0x8"));
    type_only(&mut h, "type +0x8", "const char *");
    assert_eq!(Some("8".to_string()), value_of(&h, "size +0x8"));
    assert!(!editable(&h, "size +0x8"), "a pointer's size is not typed");
    // Enter: int, its 4 bytes, one edit; the 4 after it are a gap.
    let before = revision(&h);
    type_into(&mut h, "type +0x8", "int");
    assert_eq!(before + 1, revision(&h), "{:?}", h.state().status);
    assert_eq!(Some("4".to_string()), value_of(&h, "size +0x8"));
    assert!(has(&h, "gap +0xc · 4 B"));
}

/// ATL-44: a type this tool cannot size leaves the size to be typed; so does no type. The
/// control: a type it sizes takes the box back.
#[test]
fn an_unknown_type_leaves_the_size_editable() {
    let mut h = open(tiny());
    click(&mut h, PAIR);
    type_only(&mut h, "type +0x8", typed::UNSIZED);
    assert!(
        editable(&h, "size +0x8"),
        "{} gives no size",
        typed::UNSIZED
    );
    type_only(&mut h, "type +0x8", "");
    assert!(editable(&h, "size +0x8"), "raw bytes: the size is typed");
    // Control.
    type_only(&mut h, "type +0x8", "int");
    assert!(!editable(&h, "size +0x8"));
}

/// ATL-44: a type that does not fit is refused at its field, and nothing changes: int [11] is 44
/// bytes, past TinyPair's 16. The control: int fits and is taken.
#[test]
fn a_type_that_does_not_fit_is_refused_at_its_field() {
    let mut h = open(tiny());
    click(&mut h, PAIR);
    let before = revision(&h);
    type_into(&mut h, "type +0x8", "int [11]");
    assert_eq!(before, revision(&h), "nothing changed");
    assert!(
        has(&h, "× outside: [8, 52) is past the structure's size"),
        "refused at the field"
    );
    type_into(&mut h, "type +0x8", "int");
    assert_eq!(before + 1, revision(&h));
}

/// TinyPair as its table would be with its second field a gap that an instance's accesses reach:
/// an invented instance, function and proposal (tests build their inputs).
fn with_a_proposing_gap() -> Recording {
    let mut r = tiny();
    for (_, t) in &mut r.structures.tables {
        let Ok(t) = t else { continue };
        if t.at.name != PAIR {
            continue;
        }
        let second = t.rows.iter_mut().find(|r| r.offset == 8).expect("second");
        second.name = None;
        second.ty = None;
        second.accesses = vec![atlas_api::FieldAccess {
            offset: 8,
            width: Some(4),
            access: "read".into(),
            function: "fn_atlas".into(),
            at: 0x4000,
            instance: "atlas_pair".into(),
        }];
        second.proposals = vec![atlas_api::FieldProposal {
            offset: 8,
            size: 4,
            name: "field_0x8".into(),
            ty: None,
            fact: "1 4-byte read at +0x8 by fn_atlas (first at 0x4000, through atlas_pair)".into(),
            edit: Edit::Undo,
        }];
    }
    r
}

/// ATL-44: selecting a gap shows its evidence on the right: its accesses (who, what, where) and
/// its proposals, each with Take and the fact it rests on. The control: before it is selected,
/// neither is shown.
#[test]
fn selecting_a_gap_shows_its_proposals() {
    let mut h = open(with_a_proposing_gap());
    click(&mut h, PAIR);
    assert!(has(&h, "gap +0x8 · 8 B"));
    assert!(!has_button(&h, "Take field_0x8"));
    assert!(!has(&h, "fn_atlas"));
    click(&mut h, "gap +0x8 · 8 B");
    assert!(has_button(&h, "Take field_0x8"), "the gap's proposal");
    assert!(has(
        &h,
        "1 4-byte read at +0x8 by fn_atlas (first at 0x4000, through atlas_pair)"
    ));
    assert!(has(&h, "fn_atlas"));
    assert!(has(&h, "4-byte read"));
    assert!(has(&h, "+0x8 · at 0x4000 · through atlas_pair"));
    // A field selected shows its own: no proposal.
    click(&mut h, "+0x0");
    assert!(!has_button(&h, "Take field_0x8"));
    assert!(has(&h, "no measured access reaches it"));
}

/// Every text box drawn, by its accessible label (`None` where it has none).
fn inputs(h: &Harness<'_, AtlasUi>) -> Vec<Option<String>> {
    h.query_all_by_role(Role::TextInput)
        .map(|n| n.accesskit_node().label().filter(|l| !l.is_empty()))
        .collect()
}

/// ATL-44: every input of the table has an accessible label, a visible one (its column's head, or
/// the words beside it) and a hover hint: the rows', the structure's size, the field being added,
/// the split dialog. The control: each of them is there to be counted.
#[test]
fn every_input_is_labelled() {
    let mut h = open(tiny());
    click(&mut h, PAIR);
    for head in ["offset", "size", "name", "type", STRUCTURE_SIZE] {
        assert!(has(&h, head), "no visible label {head:?}");
    }
    menu(&mut h, "+0x8", "Remove +0x8");
    button(&mut h, "Add a field at +0x8");
    let all = inputs(&h);
    let labelled: Vec<String> = all.iter().flatten().cloned().collect();
    assert_eq!(all.len(), labelled.len(), "an input with no label: {all:?}");
    for want in [
        STRUCTURE_SIZE,
        "size +0x0",
        "name +0x0",
        "type +0x0",
        "new field offset",
        "new field size",
        "new field name",
        "new field type",
    ] {
        assert!(
            labelled.iter().any(|l| l == want),
            "no {want:?} in {labelled:?}"
        );
    }
    // The split dialog's one box, with its visible label.
    menu(&mut h, "+0x0", "Split +0x0…");
    assert!(has(&h, SPLIT_AT));
    assert!(inputs(&h).iter().flatten().any(|l| l == SPLIT_AT));
    // A hover hint: the type's.
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!has(&h, hints::TYPE));
    h.get_by_role_and_label(Role::TextInput, "type +0x0")
        .hover();
    h.run_steps(31);
    assert!(has(&h, hints::TYPE), "no hint on the type");
}

/// ATL-44: Split asks where in a small dialog, and the split is one edit. The control: Cancel
/// changes nothing.
#[test]
fn split_asks_the_offset_in_a_dialog() {
    let mut h = open(tiny());
    click(&mut h, PAIR);
    let before = revision(&h);
    menu(&mut h, "+0x0", "Split +0x0…");
    button(&mut h, "Cancel");
    assert_eq!(before, revision(&h));
    assert!(!has(&h, SPLIT_AT));
    menu(&mut h, "+0x0", "Split +0x0…");
    type_into(&mut h, SPLIT_AT, "+0x4");
    assert_eq!(before + 1, revision(&h), "{:?}", h.state().status);
    assert_eq!(Some("field_0x4".to_string()), value_of(&h, "name +0x4"));
}

/// ATL-44: the structure's size is edited in its head, one edit. The control: the size it already
/// has changes nothing.
#[test]
fn the_structure_s_size_is_edited_in_its_head() {
    let mut h = open(tiny());
    click(&mut h, PAIR);
    let before = revision(&h);
    type_into(&mut h, STRUCTURE_SIZE, "16");
    assert_eq!(before, revision(&h));
    type_into(&mut h, STRUCTURE_SIZE, "24");
    assert_eq!(before + 1, revision(&h), "{:?}", h.state().status);
    assert!(has(&h, "gap +0x10 · 8 B"));
}
