//! ATL-2's walk-through (ATL-7.10): over atlas-fake's recording of atlas-app over tiny.c, a
//! function, a local and a structure are named, each with its source, and saved, reached by the
//! mouse, the menus and the standard keys only (⌘A and ⌫ in a field, ⌘S). The views are arranged once,
//! as a viewer may drag them, so each is wide enough to be drawn whole. A function's name takes no
//! source (its NID is what holds it), so its parameter is named too, with the reading it rests
//! on. Every check is paired with a control.

mod support;

use atlas_api::{Storage, Subject};
use atlas_fake::Fake;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::has;

/// Wide and tall enough that the steps, the code view and the layouts are drawn whole.
const WIDE: (f32, f32) = (2400.0, 2200.0);

/// The functions list open, the code view and the steps, in Functions.
fn harness() -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Functions);
    app.show_tab(Tab::Code);
    support::harness_sized(app, WIDE)
}

fn click(h: &mut Harness<'_, AtlasUi>, label: &str) {
    support::reveal(h, label);
    // A row of the queue before a token of the C of the same name.
    match support::queue_button(h, label) {
        Some(r) => h
            .query_all_by_role_and_label(Role::Button, label)
            .find(|n| n.rect() == r)
            .expect("the row")
            .click(),
        None => h
            .query_all_by_label(label)
            .next()
            .unwrap_or_else(|| panic!("no {label:?} drawn"))
            .click(),
    }
    h.run_steps(3);
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(3);
}

/// The field emptied (⌘A, ⌫) and `text` typed, as a person does it.
fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    // A dialog's field where the step card has one of the same label (ATL-55.4): not the card's.
    let tab = h.state().tab_rect(atlas_ui::Tab::Steps);
    let at = h
        .query_all_by_role_and_label(Role::TextInput, field)
        .map(|n| n.rect())
        .max_by_key(|r| !tab.is_some_and(|t| t.contains_rect(*r)))
        .unwrap_or_else(|| panic!("no field {field:?}"))
        .center();
    support::press_at(h, at);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.key_press(Key::Backspace);
    h.run_steps(1);
    h.event(egui::Event::Text(text.into()));
    h.run_steps(3);
}

/// As [`type_into`], into the field of the step card (the Steps tab's, where another view has a
/// field of the same label).
fn type_into_steps(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    let tab = h.state().tab_rect(atlas_ui::Tab::Steps).expect("the steps");
    let at = |h: &Harness<'_, AtlasUi>| {
        h.query_all_by_role_and_label(Role::TextInput, field)
            .find(|n| tab.contains_rect(n.rect()))
            .unwrap_or_else(|| panic!("no {field:?} in the steps"))
            .rect()
            .center()
    };
    support::press_at(h, at(h));
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.key_press(Key::Backspace);
    h.run_steps(1);
    h.event(egui::Event::Text(text.into()));
    h.run_steps(3);
}

/// The row the functions list draws for the function `nid`.
fn listed(h: &Harness<'_, AtlasUi>, nid: &str) -> String {
    let app = h.state();
    let list = app
        .atlas
        .function_list(app.atlas.revision(), &app.functions.query("libSceTiny"))
        .expect("the list");
    list.groups
        .iter()
        .flat_map(|g| &g.rows)
        .find(|r| r.function.function == nid)
        .map(|r| r.name.clone())
        .unwrap_or_else(|| panic!("{nid} is not listed"))
}

/// The token the C of the function selected draws for the local at `storage`.
fn local_token(h: &Harness<'_, AtlasUi>, storage: &Storage) -> String {
    let app = h.state();
    let f = app.sel.function.clone().expect("a function");
    let c = app
        .atlas
        .function_c(app.atlas.revision(), &f)
        .expect("the C");
    c.lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| matches!(&t.subject, Some(Subject::Local { storage: s }) if s == storage))
        .map(|t| t.text.clone())
        .expect("a token of the local")
}

fn revision(h: &Harness<'_, AtlasUi>) -> u64 {
    h.state().atlas.revision().0
}

fn history(h: &Harness<'_, AtlasUi>) -> atlas_api::History {
    let atlas = &h.state().atlas;
    atlas.history(atlas.revision()).expect("the history")
}

/// The name of the structure tiny's names/ binds, as the layouts read it.
fn structure_name(h: &Harness<'_, AtlasUi>) -> Option<String> {
    let atlas = &h.state().atlas;
    atlas
        .layout(atlas.revision(), "libSceTiny:pl1SObUN+Jg:arg0")
        .expect("the layout")
        .name
}

/// What the last edit did, as the confirmation strip says it (ATL-55.3).
fn status(h: &Harness<'_, AtlasUi>) -> String {
    support::confirmed(h).unwrap_or_default()
}

/// The source panel of what is being named opened (ATL-55.14), the code read chosen, the address
/// typed, the source used.
fn code_i_read(h: &mut Harness<'_, AtlasUi>, address: &str) {
    // A panel's "change" (ATL-55.7), not the step card's beside it; elsewhere the form's own.
    match h.state().panel_rect() {
        Some(panel) => {
            h.query_all_by_role_and_label(Role::Button, atlas_ui::blocks::edit_panel::CHANGE)
                .find(|n| panel.x_range().contains(n.rect().center().x))
                .expect("the panel's change")
                .click();
            h.run_steps(3);
        }
        None => button(h, "change: the source"),
    }
    let reading = atlas_ui::blocks::source_panel::option_label("The line selected in the code");
    assert!(has(h, &reading), "no source panel opened");
    h.get_by_role_and_label(Role::RadioButton, &reading).click();
    h.run_steps(3);
    let another = h
        .query_all_by_role_and_label(Role::RadioButton, atlas_ui::words::another_of("reading"))
        .next()
        .map(|n| n.click())
        .is_some();
    if another {
        h.run_steps(3);
    }
    type_into(h, "address", address);
    button(h, atlas_ui::blocks::source_panel::USE);
}

/// sceTinyTakesPath's argument 1 named from its step's card (ATL-55.4), with the reading the
/// function already rests on.
fn name_the_function(h: &mut Harness<'_, AtlasUi>) {
    click(h, "sceTinyTakesPath");
    click(h, "step name");
    assert!(has(
        h,
        &atlas_ui::blocks::step_card::label("What is this function called?")
    ));
    let before = revision(h);
    click(h, "step argument 1");
    type_into_steps(h, "name", "atlas_from");
    button(h, "change");
    assert!(
        has(
            h,
            &format!(
                "{} backs path's name, path's type",
                support::reading_label("sceTinyTakesPath")
            )
        ),
        "the reading the function rests on is not offered"
    );
    button(h, atlas_ui::blocks::source_panel::USE);
    button(h, "Set argument 1");
    assert_eq!(revision(h), before + 1, "the parameter was not named");
    assert_eq!(status(h), "Argument 1 is named atlas_from");
}

/// The local at RAX from 0x55b of sceTinyPassesSecond named in Customize variable, from its
/// token's menu, citing the code read at 0x55b.
fn name_the_local(h: &mut Harness<'_, AtlasUi>) {
    let row = listed(h, "1ZoQ5gVVHjk");
    // ATL-55.5: the list folded while sceTinyTakesPath was named; its button opens it again.
    if !h.state().queue.open {
        button(h, &atlas_ui::blocks::shell::show_label("function list"));
    }
    click(h, &row);
    let token = local_token(
        h,
        &Storage::Register {
            register: "RAX".into(),
            at: "0x55b".into(),
        },
    );
    h.query_all_by_label(&token)
        .next()
        .unwrap_or_else(|| panic!("no {token:?} drawn"))
        .click_secondary();
    h.run_steps(3);
    button(h, "Rename or retype…");
    assert!(h.state().code.customize_open(), "the dialog did not open");
    type_into(h, "name", "atlas_local_0");
    code_i_read(h, "0x55b");
    let before = revision(h);
    button(h, "Apply");
    assert_eq!(revision(h), before + 1, "the local was not named");
    assert!(
        !h.state().code.customize_open(),
        "Apply left the dialog open"
    );
    assert!(
        has(h, "atlas_local_0"),
        "the C does not show the local's name"
    );
    assert!(!has(h, &token), "the C still shows {token:?}");
    assert!(status(h).starts_with("atlas_local_0 is "), "{}", status(h));
}

/// Structures opened from the palette, TinyObject's name step chosen from its steps (ATL-55.9:
/// board `Structures`), its name typed into the card's own answer, `address` given as the code
/// read from the card's source; the card's button pressed.
fn name_the_structure(h: &mut Harness<'_, AtlasUi>, address: &str) {
    // ATL-55.11: no View menu; the palette's Structures.
    support::command(h, "Structures");
    if !h.state().queue.open {
        button(h, &atlas_ui::blocks::shell::show_label("structure list"));
    }
    click(h, "TinyObject");
    click(h, "step name");
    type_into(h, atlas_ui::blocks::step_card::OWN, "atlas_struct");
    // The card's source: "change" opens the source panel in the evidence column (ATL-55.14).
    button(h, "change");
    let reading = atlas_ui::blocks::source_panel::option_label("The line selected in the code");
    assert!(has(h, &reading), "no source panel opened");
    h.get_by_role_and_label(Role::RadioButton, &reading).click();
    h.run_steps(3);
    let another = h
        .query_all_by_role_and_label(Role::RadioButton, atlas_ui::words::another_of("reading"))
        .next()
        .map(|n| n.click())
        .is_some();
    if another {
        h.run_steps(3);
    }
    support::shot(h, "source-structures");
    type_into(h, "address", address);
    // Refused, the source cannot be used: the panel stays open, and the card names nothing.
    button(h, atlas_ui::blocks::source_panel::USE);
    button(h, "Use atlas_struct");
}

/// The three named, each with its source, nothing saved yet.
fn walk(h: &mut Harness<'_, AtlasUi>) {
    name_the_function(h);
    name_the_local(h);
    let before = revision(h);
    name_the_structure(h, "0x640");
    assert_eq!(revision(h), before + 1, "the structure was not named");
    assert_eq!(status(h), "The structure is named atlas_struct");
    assert!(
        h.query_all_by_label_contains("of atlas_struct, as the code touches them")
            .next()
            .is_some(),
        "Structures does not show the name"
    );
    assert_eq!(structure_name(h).as_deref(), Some("atlas_struct"));
}

#[test]
fn a_function_a_local_and_a_structure_are_named_with_their_sources_and_saved() {
    let mut h = harness();
    walk(&mut h);
    let edits = history(&h);
    assert_eq!(edits.undo.len(), 3, "{:?}", edits.undo);
    assert!(!edits.saved);
    // ⌘S, the standard key, saves what was named.
    let before = revision(&h);
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run_steps(3);
    assert_eq!(revision(&h), before + 1, "⌘S did not save");
    let saved = history(&h);
    assert!(saved.saved, "the edits are not saved");
    assert!(saved.undo.is_empty(), "what was saved is still undoable");
}

#[test]
fn control_without_a_save_the_names_are_not_saved() {
    let mut h = harness();
    walk(&mut h);
    let edits = history(&h);
    assert!(!edits.saved, "the walk saved without ⌘S");
    assert_eq!(edits.undo.len(), 3);
}

#[test]
fn control_a_structure_whose_source_is_none_is_not_named() {
    let mut h = harness();
    let before = revision(&h);
    name_the_structure(&mut h, "zz");
    assert!(
        has(&h, "× \"zz\" is not an address: 0x followed by hex digits"),
        "the refusal is not beside the address"
    );
    assert_eq!(revision(&h), before, "a name with no source was set");
    assert!(history(&h).undo.is_empty());
    assert_eq!(structure_name(&h).as_deref(), Some("TinyObject"));
}
