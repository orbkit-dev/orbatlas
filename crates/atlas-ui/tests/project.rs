//! ATL-2.7: the launcher (the project view) over atlas-fake, by accessibility label: the project
//! open, its store, firmware, libraries and sets; a project opened, made and remembered; the store
//! pointed at and a firmware picked; the File menu reaching it. Every check is paired with a
//! control.

mod support;

use atlas_api::{Store, StoreGroup};
use atlas_fake::{Fake, FakeProjects, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_of, has, shot};

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

/// The tiny recording as the project at `root`.
fn at(root: &str) -> Recording {
    let mut r = tiny();
    if let Some(p) = r.project.as_mut() {
        p.root = root.into();
    }
    r
}

fn launcher(r: Recording, projects: Vec<Recording>) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.dock = egui_dock::DockState::new(vec![Tab::Project]);
    app.projects = Some(Box::new(FakeProjects::new(projects)));
    let mut h = harness_of(app);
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

fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(2);
}

fn root(h: &Harness<'_, AtlasUi>) -> String {
    let a = &h.state().atlas;
    a.project(a.revision()).expect("a project").root
}

#[test]
fn the_launcher_shows_the_project_its_store_firmware_libraries_and_sets() {
    let mut h = launcher(tiny(), vec![]);
    assert!(has(&h, "project tiny"));
    assert!(has(&h, "../store"));
    assert!(has(&h, "ps4/firmware/11.00 · 4 file(s) · 351888 bytes"));
    assert_eq!(
        h.get_by_role_and_label(Role::ComboBox, "project firmware")
            .value()
            .as_deref(),
        Some("11.00")
    );
    assert!(has(&h, "names/libSceTiny.yaml"));
    assert!(
        has(&h, "no names file yet"),
        "libSceTinyCaller has no names"
    );
    assert!(has(&h, "tiny"));
    shot(&mut h, "launcher");
    // Control: a recording with no project shows none.
    let mut r = tiny();
    r.project = None;
    let h = launcher(r, vec![]);
    assert!(!has(&h, "../store"));
    assert!(has(&h, "not found: the project was not recorded"));
}

#[test]
fn a_project_is_opened_remembered_and_a_new_one_made() {
    let mut h = launcher(tiny(), vec![at("tiny"), at("other")]);
    type_into(&mut h, "project directory", "other");
    button(&mut h, "Open");
    assert_eq!(root(&h), "other");
    assert_eq!(h.state().recent, vec!["other".to_string()]);
    // Opened by its directory, then both are remembered, latest first.
    type_into(&mut h, "project directory", "tiny");
    button(&mut h, "Open");
    assert_eq!(root(&h), "tiny");
    assert_eq!(
        h.state().recent,
        vec!["tiny".to_string(), "other".to_string()]
    );
    button(&mut h, "Open other");
    assert_eq!(root(&h), "other", "a recent project did not open");
    // Remembered per viewer: saved and restored as the layout is.
    let saved = h.state().recent_text();
    let mut again = AtlasUi::new(Box::new(Fake::tiny()));
    again.restore_recent(&saved).expect("reads");
    assert_eq!(again.recent, vec!["other".to_string(), "tiny".to_string()]);
    type_into(&mut h, "new project directory", "fresh");
    button(&mut h, "Create");
    assert_eq!(root(&h), "fresh");
    assert!(
        !has(&h, "names/libSceTiny.yaml"),
        "a new project has libraries"
    );
    // Control: a directory that is no project is refused under the field and changes nothing,
    // and one that is a project already is not made again.
    type_into(&mut h, "project directory", "nowhere");
    button(&mut h, "Open");
    assert_eq!(root(&h), "fresh");
    assert!(has(&h, "nowhere is no project (none was recorded there)"));
    type_into(&mut h, "new project directory", "tiny");
    button(&mut h, "Create");
    assert_eq!(root(&h), "fresh");
    assert!(has(&h, "tiny is a project already: open it"));
    assert!(again.restore_recent("{not a list").is_err());
}

#[test]
fn the_store_is_pointed_at_and_a_firmware_picked() {
    let mut r = tiny();
    // A store with two firmwares, planted by the test.
    r.stores.push(Store {
        root: "/planted/store".into(),
        groups: vec![
            StoreGroup {
                group: "ps4/firmware/9.00".into(),
                files: 1,
                bytes: 1,
            },
            StoreGroup {
                group: "ps4/firmware/11.00".into(),
                files: 1,
                bytes: 1,
            },
        ],
    });
    let mut h = launcher(r, vec![]);
    let before = h.state().atlas.revision().0;
    type_into(&mut h, "store directory", "/planted/store");
    button(&mut h, "Point at the store");
    assert_eq!(
        h.state().status.as_deref(),
        Some("the store at /planted/store: 2 firmware(s)")
    );
    assert!(has(&h, "/planted/store"));
    h.get_by_role_and_label(Role::ComboBox, "project firmware")
        .click();
    h.run_steps(2);
    h.get_by_label("9.00").click();
    h.run_steps(3);
    assert_eq!(h.state().status.as_deref(), Some("reading ps4 9.00"));
    assert_eq!(h.state().atlas.revision().0, before + 2);
    // Control: a store not there is refused under its field and changes nothing.
    type_into(&mut h, "store directory", "/nowhere");
    button(&mut h, "Point at the store");
    assert!(has(&h, "no store was recorded at /nowhere"));
    assert_eq!(h.state().atlas.revision().0, before + 2);
}

#[test]
fn the_file_menu_opens_the_launcher_at_its_field() {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.dock = egui_dock::DockState::new(vec![Tab::Manual, Tab::Project]);
    let mut h = harness_of(app);
    assert!(h
        .query_by_role_and_label(Role::TextInput, "project directory")
        .is_none());
    button(&mut h, "File");
    button(&mut h, "Open a project…");
    h.run_steps(2);
    let field = h.get_by_role_and_label(Role::TextInput, "project directory");
    assert!(field.is_focused(), "the directory field is not focused");
    // Control: New project… focuses the other field.
    button(&mut h, "File");
    button(&mut h, "New project…");
    h.run_steps(2);
    assert!(h
        .get_by_role_and_label(Role::TextInput, "new project directory")
        .is_focused());
    assert!(!h
        .get_by_role_and_label(Role::TextInput, "project directory")
        .is_focused());
}

#[test]
fn control_without_a_launcher_opening_says_so() {
    let mut h = launcher(tiny(), vec![at("other")]);
    h.state_mut().projects = None;
    type_into(&mut h, "project directory", "other");
    button(&mut h, "Open");
    assert_eq!(root(&h), "tiny");
    assert_eq!(
        h.state().status.as_deref(),
        Some("no launcher: this window has one project")
    );
}

/// ATL-13: what opening the project noticed is shown under the menu bar until put away; a project
/// with no notes shows no bar (the control).
#[test]
fn the_notes_of_opening_are_shown_in_the_window() {
    let note = "the data was made with measuring digest 559afa7d, and this orbatlas's is 828aff41";
    let mut r = tiny();
    r.project.as_mut().expect("a project").notes = vec![note.into()];
    let mut h = harness_of(AtlasUi::new(Box::new(Fake::new(r))));
    assert!(has(&h, &format!("note: {note}")));
    button(&mut h, "hide the notes");
    assert!(!has(&h, &format!("note: {note}")), "put away");
    // Control: the recording as it is has no notes, and no bar.
    let h = harness_of(AtlasUi::new(Box::new(Fake::new(tiny()))));
    assert!(!h.query_all_by_label_contains("note: ").any(|_| true));
    assert!(!has(&h, "hide the notes"));
}
