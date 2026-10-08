//! ATL-12: the long jobs over atlas-fake's recordings, by accessibility label: Store > Add
//! firmware… and Add title… and Library > Measure… from the menu bar and the command palette,
//! each with its progress and Cancel; Measure in the project's library table for a library of the
//! store with no measured/ file; and the digest note's Regenerate. A refusal shows at the field it
//! names. Every check is paired with a control.

mod support;

use atlas_api::{JobState, NoteAction};
use atlas_fake::Fake;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_of, has, shot};

fn over(fake: Fake) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(fake));
    app.dock = egui_dock::DockState::new(vec![Tab::Project]);
    let mut h = harness_of(app);
    h.run_steps(2);
    h
}

fn has_button(h: &Harness<'_, AtlasUi>, label: &str) -> bool {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .is_some()
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(2);
}

/// `menu`'s item `item`, clicked from the menu bar.
fn menu(h: &mut Harness<'_, AtlasUi>, menu: &str, item: &str) {
    button(h, menu);
    button(h, item);
}

fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    // A dialog that grew (a refusal shown) is centred again on the frame after: let it settle.
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(2);
}

/// The job shown, run to its end.
fn ended(h: &mut Harness<'_, AtlasUi>) -> JobState {
    for _ in 0..400 {
        let state = h.state().jobs.progress().map(|p| p.state.clone());
        if let Some(state) = state.filter(JobState::ended) {
            h.run_steps(2);
            return state;
        }
        h.run_steps(1);
    }
    panic!(
        "no job ended: {:?} {:?} {:?}",
        h.state().jobs.form,
        h.state().jobs.refusal,
        h.state().status
    )
}

fn project(h: &Harness<'_, AtlasUi>) -> atlas_api::Project {
    let a = &h.state().atlas;
    a.project(a.revision()).expect("a project")
}

fn groups(h: &Harness<'_, AtlasUi>) -> Vec<String> {
    project(h)
        .store
        .map(|s| s.groups.into_iter().map(|g| g.group).collect())
        .unwrap_or_default()
}

#[test]
fn store_add_firmware_from_the_menu_runs_with_progress_and_a_refusal_shows_at_its_field() {
    let mut h = over(Fake::stale().paced(30));
    menu(&mut h, "Store", "Add firmware…");
    assert!(has(&h, "Add firmware"), "no form");
    type_into(&mut h, "dump directory", "../dump");
    type_into(&mut h, "firmware", "11.00");
    button(&mut h, "Start");
    // Control: a firmware the store holds is refused at its field, and nothing starts.
    assert!(has(&h, "ps4/firmware/11.00 is in the store already"));
    assert!(h.state().jobs.progress().is_none(), "a refused job started");
    type_into(&mut h, "firmware", "9.00");
    type_into(&mut h, "platform", "ps3");
    button(&mut h, "Start");
    assert!(has(&h, "\"ps3\" is not a platform: ps4 or ps5"));
    type_into(&mut h, "platform", "ps4");
    let at = h.state().atlas.revision();
    button(&mut h, "Start");
    assert!(
        has(&h, "adding ps4 9.00 from ../dump to the store"),
        "no progress"
    );
    assert!(has_button(&h, "Cancel"), "a running job offers no Cancel");
    assert!(
        !groups(&h).contains(&"ps4/firmware/9.00".to_string()),
        "applied before it ended"
    );
    assert_eq!(
        ended(&mut h),
        JobState::Succeeded {
            message: "ps4/firmware/9.00: 4 file(s) added to the store".into()
        }
    );
    shot(&mut h, "job-add-firmware");
    assert!(has(
        &h,
        "done: ps4/firmware/9.00: 4 file(s) added to the store"
    ));
    assert!(h.state().atlas.revision().0 > at.0);
    assert!(groups(&h).contains(&"ps4/firmware/9.00".to_string()));
    button(&mut h, "Close");
    assert!(!h.state().jobs.open(), "Close left the dialog");
}

#[test]
fn store_add_title_from_the_palette_and_a_refused_id_shows_at_its_field() {
    let mut h = over(Fake::stale());
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "command")
        .type_text("Add title");
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert!(!h.state().palette.open);
    assert!(has(&h, "Add title"), "the palette did not run it");
    type_into(&mut h, "title directory", "../apps");
    type_into(&mut h, "corpus id", "NOT AN ID");
    button(&mut h, "Start");
    assert!(has(
        &h,
        "\"NOT AN ID\" is not a corpus id: a title id (CUSA03173) or lower-case letters, digits and -"
    ));
    type_into(&mut h, "corpus id", "tinyapps");
    button(&mut h, "Start");
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    assert!(groups(&h).contains(&"ps4/callers/tinyapps".to_string()));
    // Control: a form closed starts nothing.
    button(&mut h, "Close");
    menu(&mut h, "Store", "Add title…");
    button(&mut h, "Close");
    assert!(!h.state().jobs.open());
    assert!(h.state().jobs.progress().is_none());
}

#[test]
fn library_measure_cancelled_changes_nothing_and_run_to_its_end_measures_it() {
    let mut h = over(Fake::stale().paced(30));
    menu(&mut h, "Library", "Measure…");
    type_into(&mut h, "library", "libSceTinyCaller");
    let at = h.state().atlas.revision();
    button(&mut h, "Start");
    assert!(has(&h, "measuring libSceTinyCaller"));
    assert!(has_button(&h, "Cancel"));
    button(&mut h, "Cancel");
    assert_eq!(ended(&mut h), JobState::Cancelled);
    assert!(has(&h, "cancelled: nothing changed"));
    assert_eq!(h.state().atlas.revision(), at, "a cancelled job bumped it");
    assert_eq!(project(&h).unmeasured, vec!["libSceTinyCaller".to_string()]);
    button(&mut h, "Close");
    // Control: not cancelled, it measures the library, which the store then holds measured.
    menu(&mut h, "Library", "Measure…");
    type_into(&mut h, "library", "libSceTinyCaller");
    button(&mut h, "Start");
    shot(&mut h, "job-measure-running");
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    assert!(h.state().atlas.revision().0 > at.0);
    assert!(project(&h).unmeasured.is_empty());
}

#[test]
fn a_library_of_the_store_not_measured_shows_measure_in_the_project_s_table() {
    let mut h = over(Fake::stale());
    assert!(has(&h, "not measured"));
    assert!(!has_button(&h, "Open libSceTinyCaller"));
    shot(&mut h, "job-project-unmeasured");
    button(&mut h, "Measure libSceTinyCaller");
    assert!(has(&h, "measuring libSceTinyCaller"));
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    button(&mut h, "Close");
    assert!(!has_button(&h, "Measure libSceTinyCaller"));
    assert!(has_button(&h, "Open libSceTinyCaller"));
    // Control: tiny's project, every library of its store measured, offers no Measure.
    let h = over(Fake::tiny());
    assert!(!h.query_all_by_label_contains("Measure lib").any(|_| true));
    assert!(!has(&h, "not measured"));
}

#[test]
fn the_digest_note_s_regenerate_runs_and_the_note_goes_and_a_failed_run_keeps_it() {
    let note = |h: &Harness<'_, AtlasUi>| {
        h.query_all_by_label_contains("note: the data was made with measuring digest")
            .any(|_| true)
    };
    let mut h = over(Fake::stale());
    assert!(note(&h));
    shot(&mut h, "job-digest-note");
    button(&mut h, "Regenerate");
    assert!(has(&h, "regenerating measured/"));
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    button(&mut h, "Close");
    assert!(!note(&h), "the note stayed after Regenerate");
    assert!(!has_button(&h, "Regenerate"));
    // Control: tiny's Regenerate fails (no image of its store exports libSceTinyOuter): the
    // project is as it was, and the note stays.
    let mut r = Fake::tiny().recording().clone();
    let p = r.project.as_mut().expect("a project");
    p.notes =
        vec!["the data was made with measuring digest 0000, and this orbatlas's is 828a".into()];
    p.actions = vec![NoteAction {
        note: 0,
        title: "Regenerate".into(),
        job: atlas_api::Job::Regenerate,
    }];
    let mut h = over(Fake::new(r));
    let at = h.state().atlas.revision();
    button(&mut h, "Regenerate");
    assert!(matches!(ended(&mut h), JobState::Failed { .. }));
    let failed =
        atlas_ui::words::plain("the run failed: measured/ and orbatlas.toml are kept as they were");
    assert!(has(&h, &format!("failed: {failed}; nothing changed")));
    button(&mut h, "Close");
    assert_eq!(h.state().atlas.revision(), at);
    assert!(note(&h), "a failed run took the note away");
}
