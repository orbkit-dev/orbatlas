//! ATL-2.7, ATL-55.10: the Project screen over atlas-fake (boards `Project` and
//! `ProjectDialogs`), by accessibility label: where the viewer left off, the sets and the
//! libraries counted, what orbsdk gets, what is looked at (the firmware the names are for fixed),
//! where the files are; the dialogs in the result's place: a project opened, made with its store
//! and its firmware, and remembered; another store checked before anything changes. Every check
//! is paired with a control.

mod support;

use atlas_api::{Store, StoreGroup};
use atlas_fake::{Fake, FakeProjects, Recording};
use atlas_ui::{words, AtlasUi, Tab};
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

/// The recent projects' directories, the latest first.
fn roots(recent: &[atlas_ui::Recent]) -> Vec<&str> {
    recent.iter().map(|r| r.root.as_str()).collect()
}

fn firmware(h: &Harness<'_, AtlasUi>) -> Option<String> {
    let a = &h.state().atlas;
    a.project(a.revision()).expect("a project").firmware
}

#[test]
fn the_project_shows_its_sets_libraries_result_and_files() {
    let mut h = launcher(tiny(), vec![]);
    assert!(has(&h, "tiny"), "the project's directory");
    assert!(has(
        &h,
        &words::store_line("../store", "ps4", &["11.00".into()])
    ));
    // The firmware the names are for, fixed: said, never picked here.
    assert!(has(&h, &words::firmware_fixed("11.00")));
    assert!(h
        .query_by_role_and_label(Role::ComboBox, "project firmware")
        .is_none());
    // The libraries counted, each with Open; the set with Work on it.
    for l in ["libSceTiny", "libSceTinyCaller", "libSceTinyOuter"] {
        assert!(has(&h, &format!("Open {l}")), "no Open {l}");
    }
    assert!(has(&h, "68"), "libSceTiny's functions are not counted");
    assert!(has(&h, "Work on tiny"));
    assert!(has(&h, &words::header_path("libSceTiny")));
    assert!(has(&h, words::PREVIEW_IN_BROWSER));
    shot(&mut h, "launcher");
    // Control: a recording with no project shows none, and says why.
    let mut r = tiny();
    r.project = None;
    let h = launcher(r, vec![]);
    assert!(!has(
        &h,
        &words::store_line("../store", "ps4", &["11.00".into()])
    ));
    // ATL-55.11, board `States`: no project open says so, and the two ways on.
    assert!(has(&h, words::NO_PROJECT));
    assert!(h
        .query_all_by_role_and_label(egui::accesskit::Role::Button, words::OPEN_A_PROJECT)
        .next()
        .is_some());
}

#[test]
fn where_the_viewer_left_off_is_picked_up_by_continue_and_enter() {
    let f = Fake::tiny()
        .recording()
        .functions
        .iter()
        .find(|(_, n)| n == "sceTinyTakesPath")
        .map(|(f, _)| f.clone())
        .expect("sceTinyTakesPath");
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.sel.function = Some(f.clone());
    app.show_tab(Tab::Project);
    let mut h = harness_of(app);
    h.run_steps(3);
    assert!(has(&h, words::PICK_UP));
    assert!(has(&h, "sceTinyTakesPath"));
    button(&mut h, words::CONTINUE);
    assert!(
        h.state().shown(Tab::Steps),
        "Continue did not go to its steps"
    );
    // Enter does the same.
    h.state_mut().show_tab(Tab::Project);
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(h.state().shown(Tab::Steps), "Enter did not continue");
    // Control: with no function selected there is nothing to pick up.
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.sel.function = None;
    app.show_tab(Tab::Project);
    let h = harness_of(app);
    assert!(!has(&h, words::PICK_UP));
}

#[test]
fn a_project_is_opened_remembered_and_a_new_one_made_with_its_store_and_firmware() {
    let mut h = launcher(tiny(), vec![at("tiny"), at("other")]);
    // The dialog takes the result's place.
    button(&mut h, words::OPEN_ANOTHER);
    assert!(has(&h, words::OPEN_A_PROJECT));
    assert!(
        !has(&h, words::FILES),
        "the panel is not in the result's place"
    );
    type_into(&mut h, "project directory", "other");
    button(&mut h, words::OPEN);
    assert_eq!(root(&h), "other");
    assert_eq!(roots(&h.state().recent), vec!["other"]);
    button(&mut h, words::OPEN_ANOTHER);
    type_into(&mut h, "project directory", "tiny");
    button(&mut h, words::OPEN);
    assert_eq!(root(&h), "tiny");
    assert_eq!(roots(&h.state().recent), vec!["tiny", "other"]);
    button(&mut h, words::OPEN_ANOTHER);
    button(&mut h, "Open other");
    assert_eq!(root(&h), "other", "a recent project did not open");
    // Remembered per viewer: saved and restored as the layout is.
    let saved = h.state().recent_text();
    let mut again = AtlasUi::new(Box::new(Fake::tiny()));
    again.restore_recent(&saved).expect("reads");
    assert_eq!(roots(&again.recent), vec!["other", "tiny"]);
    // A new project, its store and the firmware its names are for, picked when it is made.
    button(&mut h, words::OPEN_ANOTHER);
    type_into(&mut h, "new project directory", "fresh");
    assert!(
        has(&h, words::PICK_A_STORE),
        "a firmware offered with no store"
    );
    type_into(&mut h, "new project store", "../store");
    assert!(has(&h, "PS4 11.00"), "the store's firmware is not offered");
    assert!(has(&h, words::FIRMWARE_FIXED_NOTE));
    button(&mut h, words::CREATE);
    assert_eq!(root(&h), "fresh");
    assert_eq!(firmware(&h).as_deref(), Some("11.00"));
    assert!(!has(&h, "Open libSceTiny"), "a new project has libraries");
    // Control: a directory that is no project is refused under the field and changes nothing,
    // one that is a project already is not made again, and a store not there is refused at its
    // field.
    button(&mut h, words::OPEN_ANOTHER);
    type_into(&mut h, "project directory", "nowhere");
    button(&mut h, words::OPEN);
    assert_eq!(root(&h), "fresh");
    assert!(has(&h, "nowhere is no project (none was recorded there)"));
    type_into(&mut h, "new project directory", "tiny");
    button(&mut h, words::CREATE);
    assert_eq!(root(&h), "fresh");
    assert!(has(&h, "tiny is a project already: open it"));
    type_into(&mut h, "new project directory", "elsewhere");
    type_into(&mut h, "new project store", "/nowhere");
    button(&mut h, words::CREATE);
    assert_eq!(root(&h), "fresh");
    assert!(has(&h, "no store was recorded at /nowhere"));
    assert!(again.restore_recent("{not a list").is_err());
}

fn planted(groups: &[&str]) -> Store {
    Store {
        root: "/planted/store".into(),
        groups: groups
            .iter()
            .map(|g| StoreGroup {
                group: format!("ps4/firmware/{g}"),
                files: 1,
                bytes: 1,
            })
            .collect(),
    }
}

#[test]
fn another_store_is_checked_before_anything_changes() {
    // A store without the project's firmware: said, and it cannot be used.
    let mut r = tiny();
    r.stores.push(planted(&["9.00"]));
    let mut h = launcher(r, vec![]);
    let before = h.state().atlas.revision();
    button(&mut h, words::ANOTHER_STORE);
    type_into(&mut h, "store directory", "/planted/store");
    assert!(has(
        &h,
        &format!("✓ {}", words::found_firmware("ps4", "9.00", false))
    ));
    assert!(has(
        &h,
        &format!("✗ {}", words::found_firmware("ps4", "11.00", true))
    ));
    assert!(has(&h, &words::store_unusable("11.00")));
    assert!(!has(&h, words::USE_STORE));
    assert_eq!(
        h.state().atlas.revision(),
        before,
        "a check changed the project"
    );
    button(&mut h, &words::keep_store("../store"));
    assert!(has(&h, words::FILES), "Keep did not close the check");
    // A store with it: Use this store points the project at it.
    let mut r = tiny();
    r.stores.push(planted(&["9.00", "11.00"]));
    let mut h = launcher(r, vec![]);
    let before = h.state().atlas.revision().0;
    button(&mut h, words::ANOTHER_STORE);
    type_into(&mut h, "store directory", "/planted/store");
    assert!(has(&h, words::STORE_USABLE));
    button(&mut h, words::USE_STORE);
    assert_eq!(
        h.state().status.as_deref(),
        Some("the store at /planted/store: 2 firmware(s)")
    );
    assert_eq!(h.state().atlas.revision().0, before + 1);
    assert!(has(
        &h,
        &words::store_line("/planted/store", "ps4", &["9.00".into(), "11.00".into()])
    ));
    // Control: a store not there is refused in the check and changes nothing.
    button(&mut h, words::ANOTHER_STORE);
    type_into(&mut h, "store directory", "/nowhere");
    assert!(has(&h, "refused: no store was recorded at /nowhere"));
    assert_eq!(h.state().atlas.revision().0, before + 1);
}

/// docs/ui/redesign.md 11.7: the project's firmware is fixed when it is made; another is only
/// compared with. The control: the firmware it has is no change, and is not refused.
#[test]
fn the_project_s_firmware_cannot_be_changed() {
    let mut r = tiny();
    r.stores[0].groups.push(StoreGroup {
        group: "ps4/firmware/9.00".into(),
        files: 1,
        bytes: 1,
    });
    r.project
        .as_mut()
        .expect("a project")
        .firmwares
        .push(atlas_api::Choice {
            id: "9.00".into(),
            text: "9.00".into(),
        });
    let mut fake = Fake::new(r);
    use atlas_api::{Atlas, Configure, ProjectChange};
    let change = |against: atlas_api::Revision, f: &str| Configure {
        against,
        change: ProjectChange::Firmware {
            platform: "ps4".into(),
            firmware: f.into(),
        },
    };
    let c = change(fake.revision(), "9.00");
    match fake.configure(c) {
        Err(atlas_api::Refusal::Refused { field, why }) => {
            assert_eq!(field.as_deref(), Some("firmware"));
            assert_eq!(why, atlas_api::firmware_fixed("ps4", "11.00"));
        }
        other => panic!("{other:?}"),
    }
    let c = change(fake.revision(), "11.00");
    assert!(fake.configure(c).is_ok());
}

#[test]
fn the_file_menu_opens_the_project_s_dialog_at_its_field() {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Manual);
    let mut h = harness_of(app);
    assert!(h
        .query_by_role_and_label(Role::TextInput, "project directory")
        .is_none());
    support::command(&mut h, "Open a project…");
    h.run_steps(2);
    let field = h.get_by_role_and_label(Role::TextInput, "project directory");
    assert!(field.is_focused(), "the directory field is not focused");
    // Control: New project… focuses the other field.
    support::command(&mut h, "Start a new project…");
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
    button(&mut h, words::OPEN_ANOTHER);
    type_into(&mut h, "project directory", "other");
    button(&mut h, words::OPEN);
    assert_eq!(root(&h), "tiny");
    // ATL-55.3: said in the dialog, beside what asked it, never in the status bar.
    assert!(has(
        &h,
        "refused: this window has one project: it opens no other"
    ));
    assert_eq!(h.state().status, None);
}

/// ATL-13: what opening the project noticed is shown in the strip, leading to Project (ATL-55.11:
/// no notes bar), and in Project as its own card; a project with no notes shows no strip (the
/// control).
#[test]
fn the_notes_of_opening_are_shown_in_the_window() {
    let note = "the data was made with measuring digest 559afa7d, and this orbatlas's is 828aff41";
    let mut r = tiny();
    r.project.as_mut().expect("a project").notes = vec![note.into()];
    let mut h = harness_of(AtlasUi::new(Box::new(Fake::new(r.clone()))));
    let strip = |n: &str| {
        atlas_ui::blocks::confirmation::label(&format!(
            "{} {}",
            atlas_ui::words::NOTICED,
            atlas_ui::words::plain(n)
        ))
    };
    assert!(has(&h, &strip(note)), "no strip of the note");
    button(&mut h, atlas_ui::words::OPEN_PROJECT);
    assert!(h.state().shown(Tab::Project));
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::Project);
    let h = harness_of(app);
    assert!(h
        .query_all_by_label_contains("measuring digest 559afa7d")
        .any(|_| true));
    // Control: the recording as it is has no notes, and no strip.
    let h = harness_of(AtlasUi::new(Box::new(Fake::new(tiny()))));
    assert!(!h
        .query_all_by_label_contains(atlas_ui::words::NOTICED)
        .any(|_| true));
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

/// The rows of the functions queue: counted from the list asked as the view asks it.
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
    assert!(has(&h, &format!("refused: {why}")));
}

#[test]
fn the_functions_list_opens_a_library_by_its_own_picker() {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Functions);
    let mut h = harness_of(app);
    let library = atlas_ui::views::functions::library_choice("libSceTiny");
    h.get_by_role_and_label(Role::Button, &library).click();
    h.run_steps(2);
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
fn a_set_worked_on_in_the_project_filters_the_list_and_is_cleared_there() {
    let mut h = beside(tiny());
    h.state_mut().show_tab(Tab::Functions);
    h.run_steps(3);
    let all = rows(&h);
    assert!(all > 2, "{all} rows");
    let library = atlas_ui::views::functions::library_choice("libSceTiny");
    let narrowed = "3 functions of set tiny in 2 libraries.";
    assert!(!has(&h, narrowed));
    h.state_mut().show_tab(Tab::Project);
    h.run_steps(3);
    button(&mut h, "Work on tiny");
    assert_eq!(
        h.state().workspace,
        atlas_ui::workspace::Workspace::Functions
    );
    assert_eq!(h.state().functions.set.as_deref(), Some("tiny"));
    assert!(has(&h, narrowed), "the queue's scope names the set");
    assert_eq!(rows(&h), 3, "the set did not narrow the list");
    shot(&mut h, "project-set-filter");
    // Control: the library chosen in the queue's scope, every function is listed again.
    button(&mut h, &library);
    assert_eq!(h.state().functions.set, None);
    assert!(!has(&h, narrowed));
    assert_eq!(rows(&h), all);
}

/// ATL-31: the progress is a query of its own: each library counted by the queue's groups; a
/// library still counted again shows the numbers it had, said to be counted again. The controls:
/// settled, nothing says so; with no progress recorded the screen still shows the project, and
/// says why there are no numbers.
#[test]
fn the_progress_is_its_own_query_and_a_library_counted_again_says_so() {
    let p = tiny().progress.expect("the progress is recorded");
    let l = p.libraries.first().expect("a library's progress");
    let counts = words::counts(&l.tally);
    let computing = words::counting(std::slice::from_ref(&l.library));
    let h = launcher(tiny(), vec![]);
    assert!(has(&h, &counts[0].to_string()));
    assert!(!has(&h, &computing));
    let mut r = tiny();
    if let Some(p) = r.progress.as_mut() {
        p.computing = vec![l.library.clone()];
    }
    let h = launcher(r, vec![]);
    assert!(has(&h, &computing), "{computing}");
    assert!(
        has(&h, &counts[0].to_string()),
        "the numbers from before are gone"
    );
    let mut r = tiny();
    r.progress = None;
    let h = launcher(r, vec![]);
    assert!(has(&h, "Open libSceTiny"));
    assert!(has(
        &h,
        "no progress is shown: the progress was not recorded"
    ));
}

/// A store holding PS4 11.00 and PS5 7.00, as a recording holds it.
fn both() -> Store {
    Store {
        root: "/both/store".into(),
        groups: ["ps4/firmware/11.00", "ps5/firmware/7.00"]
            .iter()
            .map(|g| StoreGroup {
                group: g.to_string(),
                files: 1,
                bytes: 1,
            })
            .collect(),
    }
}

/// ATL-64: the window as the desktop starts it with no project: Project, saying so; Open a project
/// opens one and remembers it with its platform and firmware; Start a new one makes one for PS5
/// from a store holding both, the platform picked with its firmware (ATL-66.5). The control: a
/// window started over a project starts where it always did.
#[test]
fn with_no_project_the_window_starts_at_project_and_opens_or_makes_one() {
    let mut none = tiny();
    none.project = None;
    none.stores.push(both());
    let mut opened = at("tiny");
    opened.stores.push(both());
    let projects = FakeProjects::new(vec![opened]);
    let app = atlas_ui::start(
        Box::new(Fake::new(none)),
        Some(Box::new(projects)),
        AtlasUi::new,
    );
    let mut h = harness_of(app);
    h.run_steps(3);
    assert!(h.state().shown(Tab::Project), "it did not start at Project");
    assert!(has(&h, words::NO_PROJECT));
    shot(&mut h, "no-project");
    button(&mut h, words::OPEN_A_PROJECT);
    type_into(&mut h, "project directory", "tiny");
    button(&mut h, words::OPEN);
    assert_eq!(root(&h), "tiny");
    assert_eq!(
        h.state().recent,
        vec![atlas_ui::Recent {
            root: "tiny".into(),
            platform: "ps4".into(),
            firmware: Some("11.00".into()),
        }]
    );
    button(&mut h, words::OPEN_ANOTHER);
    assert!(has(&h, &words::recent_line("tiny", "ps4", Some("11.00"))));
    type_into(&mut h, "new project directory", "five");
    type_into(&mut h, "new project store", "/both/store");
    assert!(has(&h, "PS4 11.00"), "PS4 11.00 not offered");
    h.get_by_role_and_label(Role::Button, "PS5 7.00").click();
    h.run_steps(2);
    shot(&mut h, "new-ps5");
    button(&mut h, words::CREATE);
    assert_eq!(root(&h), "five");
    let a = &h.state().atlas;
    let p = a.project(a.revision()).expect("a project");
    assert_eq!(
        (p.platform.as_str(), p.firmware.as_deref()),
        ("ps5", Some("7.00"))
    );
    // Control: started over a project, the window is not sent to Project.
    let app = atlas_ui::start(Box::new(Fake::tiny()), None, AtlasUi::new);
    let h = harness_of(app);
    assert!(!h.state().shown(Tab::Project));
}
