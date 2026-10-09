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
    app.show_tab(Tab::Project);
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
    assert!(has(&h, "ps4/firmware/11.00 · 4 file(s) · 353520 bytes"));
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
    assert!(has(&h, "the project was not recorded"));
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
    app.show_tab(Tab::Manual);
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
    // ATL-55.3: said in the launcher, beside what asked it, never in the status bar.
    assert!(has(&h, "this window has one project: it opens no other"));
    assert_eq!(h.state().status, None);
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

/// ATL-14: the project view, over the tiny recording (ATL-55.5: Project's workspace; the list is
/// Functions').
fn beside(r: Recording) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::Project);
    let mut h = harness_of(app);
    h.run_steps(2);
    h
}

/// The rows of the functions queue: counted from the list asked as the view asks it (ATL-55.6: a
/// folded group draws none of its rows, so they are not counted by what is drawn; the queue's
/// scope note says what it lists).
fn rows(h: &Harness<'_, AtlasUi>) -> usize {
    let app = h.state();
    let library = app
        .sel
        .function
        .as_ref()
        .map(|f| f.library.clone())
        .unwrap_or_default();
    let q = app.functions.query(&library);
    app.atlas
        .function_list(app.atlas.revision(), &q)
        .map(|l| l.groups.iter().map(|g| g.rows.len()).sum::<usize>())
        .unwrap_or(0)
}

fn library_shown(h: &Harness<'_, AtlasUi>) -> Option<String> {
    h.state().sel.function.as_ref().map(|f| f.library.clone())
}

#[test]
fn a_library_with_no_names_file_is_opened_from_the_project_at_its_first_function() {
    let mut h = beside(tiny());
    assert_eq!(library_shown(&h).as_deref(), Some("libSceTiny"));
    // Every library measured has Open, the two with no names file included.
    for l in ["libSceTiny", "libSceTinyCaller", "libSceTinyOuter"] {
        assert!(
            h.query_by_role_and_label(Role::Button, &format!("Open {l}"))
                .is_some(),
            "no Open {l}"
        );
    }
    let first = {
        let a = &h.state().atlas;
        let l = a
            .function_list(a.revision(), &atlas_api::ListQuery::of("libSceTinyCaller"))
            .expect("the caller's list");
        l.groups
            .iter()
            .flat_map(|g| &g.rows)
            .next()
            .expect("a row")
            .clone()
    };
    let before = h.state().atlas.revision();
    button(&mut h, "Open libSceTinyCaller");
    assert_eq!(h.state().sel.function.as_ref(), Some(&first.function));
    assert_eq!(h.state().status.as_deref(), Some("libSceTinyCaller opened"));
    // Opening is no edit.
    assert_eq!(h.state().atlas.revision(), before);
    h.state_mut().show_tab(Tab::Functions);
    h.run_steps(3);
    // ATL-55.6: the queue's scope names the library opened.
    assert!(has(
        &h,
        &atlas_ui::views::functions::library_choice("libSceTinyCaller")
    ));
    assert!(
        has(
            &h,
            &atlas_ui::words::entry(&first.name, &first.function, first.named)
        ),
        "the list shows the caller's functions"
    );
    shot(&mut h, "project-opened-library");
    // Control: a library whose list is not recorded does not open, and the one shown stays.
    let mut r = tiny();
    r.project
        .as_mut()
        .expect("a project")
        .libraries
        .push(atlas_api::ProjectLibrary {
            library: "libSceNowhere".into(),
            named: false,
        });
    let mut h = beside(r);
    button(&mut h, "Open libSceNowhere");
    assert_eq!(library_shown(&h).as_deref(), Some("libSceTiny"));
    // ATL-55.3: under the table its Open is in, never in the status bar.
    let (library, why) = h
        .state()
        .project
        .library_refused
        .clone()
        .expect("the refusal kept beside the Open");
    assert_eq!(library, "libSceNowhere");
    assert!(why.starts_with("libSceNowhere did not open: "), "{why}");
    assert!(has(&h, &why));
}

#[test]
fn the_functions_list_opens_a_library_by_its_own_picker() {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Functions);
    let mut h = harness_of(app);
    // ATL-55.6: the scope's library, chosen, opens the menu of every library.
    let library = atlas_ui::views::functions::library_choice("libSceTiny");
    h.get_by_role_and_label(Role::Button, &library).click();
    h.run_steps(2);
    // The picker lists every library the project measures, not only the one opened first.
    assert!(has(&h, "libSceTinyOuter"));
    h.get_by_label("libSceTinyCaller").click();
    h.run_steps(3);
    assert_eq!(library_shown(&h).as_deref(), Some("libSceTinyCaller"));
    // Control: a library whose list the recording lacks is not opened, and says why.
    let library = atlas_ui::views::functions::library_choice("libSceTinyCaller");
    h.get_by_role_and_label(Role::Button, &library).click();
    h.run_steps(2);
    let shown = h.state().sel.function.clone();
    h.get_by_label("libSceTinyOuter").click();
    h.run_steps(3);
    assert_eq!(h.state().sel.function, shown);
    // ATL-55.3: under the picker that asked it.
    let why = h
        .state()
        .functions
        .refused
        .clone()
        .expect("the refusal under the picker");
    assert!(why.starts_with("libSceTinyOuter did not open: "), "{why}");
    assert!(has(&h, &why));
}

#[test]
fn a_set_picked_in_the_project_filters_the_list_and_is_cleared_there() {
    let mut h = beside(tiny());
    // The list, as Functions shows it with its queue open (ATL-55.5: not beside the project).
    h.state_mut().show_tab(Tab::Functions);
    h.run_steps(3);
    let all = rows(&h);
    assert!(all > 2, "{all} rows");
    // ATL-55.6: the queue's scope is the library.
    let library = atlas_ui::views::functions::library_choice("libSceTiny");
    let narrowed = "2 functions of set tiny in libSceTiny.";
    assert!(!has(&h, narrowed));
    h.state_mut().show_tab(Tab::Project);
    h.run_steps(3);
    button(&mut h, "tiny");
    assert_eq!(
        h.state().workspace,
        atlas_ui::workspace::Workspace::Functions
    );
    assert_eq!(h.state().functions.set.as_deref(), Some("tiny"));
    assert!(has(&h, narrowed), "the queue's scope names the set");
    assert_eq!(rows(&h), 2, "the set did not narrow the list");
    shot(&mut h, "project-set-filter");
    // Control: the library chosen in the queue's scope, every function is listed again.
    button(&mut h, &library);
    assert_eq!(h.state().functions.set, None);
    assert!(!has(&h, narrowed));
    assert_eq!(rows(&h), all);
}

/// ATL-31: the progress is a query of its own: each library's rows and mean; a library still
/// computing shows the progress it had, said to be computing. The controls: settled, nothing says
/// computing; with no progress recorded the launcher still shows the project, and says why there
/// is no progress.
#[test]
fn the_progress_is_its_own_query_and_a_library_computing_says_so() {
    let p = tiny().progress.expect("the progress is recorded");
    let l = p.libraries.first().expect("a library's progress");
    let text = format!("{} entries · mean {:.1}%", l.entries, l.mean_percent);
    let computing = format!("{text} · computing…");
    let h = launcher(tiny(), vec![]);
    assert!(has(&h, &text), "{text}");
    assert!(!has(&h, &computing));

    let mut r = tiny();
    if let Some(p) = r.progress.as_mut() {
        p.computing = vec![l.library.clone()];
    }
    let h = launcher(r, vec![]);
    assert!(has(&h, &computing), "{computing}");
    assert!(!has(&h, &text));

    let mut r = tiny();
    r.progress = None;
    let h = launcher(r, vec![]);
    assert!(has(&h, "project tiny"));
    assert!(!has(&h, &text));
    assert!(has(
        &h,
        "no progress is shown: the progress was not recorded"
    ));
}
