//! ATL-12, ATL-55.10: the long jobs over atlas-fake's recordings, by accessibility label. Each
//! runs in the row it belongs to, with Cancel beside it, and never covers the screen
//! (docs/ui/redesign.md 6, boards `Project` and `ProjectDialogs`): a firmware dump and a title
//! from their panels in Project's result column (Store > Add firmware… and the palette reach
//! them), a library of the store not measured from its row's Measure, measured/ from the digest
//! card's Regenerate measurements. A refusal shows at the field it names, or in the row. Every
//! check is paired with a control.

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
    app.show_tab(Tab::Project);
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

fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(2);
}

/// The job shown, run to its end: frames enough for the longest recorded job, paced (Regenerate's
/// lines, the identity kind's files among them since ATL-100.5).
fn ended(h: &mut Harness<'_, AtlasUi>) -> JobState {
    for _ in 0..1000 {
        let state = h.state().jobs.progress().map(|p| p.state.clone());
        if let Some(state) = state.filter(JobState::ended) {
            h.run_steps(3);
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

/// No window covers the screen while a job runs: the material's own buttons are still there and
/// still answer (the old progress dialog was modal).
fn screen_answers(h: &mut Harness<'_, AtlasUi>) {
    assert!(has_button(h, "Work on tiny"), "the sets are not drawn");
    let set = h.state().functions.set.clone();
    button(h, "Work on tiny");
    assert_eq!(
        h.state().functions.set.as_deref(),
        Some("tiny"),
        "the screen did not answer while the job ran"
    );
    h.state_mut().functions.set = set;
    h.state_mut().show_tab(Tab::Project);
    h.run_steps(2);
}

#[test]
fn a_firmware_dump_from_the_menu_runs_in_its_row_and_a_refusal_shows_at_its_field() {
    let mut h = over(Fake::stale().paced(30));
    // Control: before it is asked, no panel takes the result's place.
    assert!(!has(&h, atlas_ui::words::DUMP_TITLE));
    support::command(&mut h, "Add a firmware dump to the store…");
    assert!(has(&h, atlas_ui::words::DUMP_TITLE), "no panel");
    assert!(
        !has(&h, atlas_ui::words::FILES),
        "the panel is not in the result's place"
    );
    // ATL-59.26: nothing is read before a dump is named, and no platform or firmware is asked.
    assert!(!has(&h, atlas_ui::words::READ_FROM_DUMP));
    assert!(h.query_by_label("platform").is_none() && h.query_by_label("firmware").is_none());
    // A dump nobody recorded is refused under its field, nothing read of it.
    type_into(&mut h, "dump directory", "../nowhere");
    assert!(has(&h, "no dump was recorded at ../nowhere"));
    assert!(!has(&h, atlas_ui::words::READ_FROM_DUMP));
    // Read as it is typed: its platform, and its firmware where the firmware table states one for
    // what it carries; tiny's carries what no row states, so the firmware is asked.
    type_into(&mut h, "dump directory", "../dump");
    assert!(has(&h, atlas_ui::words::READ_FROM_DUMP));
    assert!(has(&h, &atlas_ui::words::dump_read("ps4", None, 6, 444968)));
    assert!(has(&h, atlas_ui::words::FIRMWARE_NOT_READ));
    shot(&mut h, "job-read-dump");
    type_into(&mut h, "firmware", "11.00");
    button(&mut h, atlas_ui::words::COPY_INTO_STORE);
    // Control: a firmware the store holds is refused at its field, and nothing starts.
    assert!(has(&h, "ps4/firmware/11.00 is in the store already"));
    assert!(h.state().jobs.progress().is_none(), "a refused job started");
    type_into(&mut h, "firmware", "9.00");
    let at = h.state().atlas.revision();
    button(&mut h, atlas_ui::words::COPY_INTO_STORE);
    // In its row under where the files are, with Cancel beside it.
    let adding = atlas_ui::words::adding("ps4", "9.00");
    assert!(has(&h, &adding), "no row");
    assert!(has(&h, atlas_ui::words::FILES), "the panel stayed");
    assert!(has_button(&h, &format!("Cancel {adding}")));
    assert!(
        !groups(&h).contains(&"ps4/firmware/9.00".to_string()),
        "applied before it ended"
    );
    screen_answers(&mut h);
    shot(&mut h, "job-add-firmware");
    assert_eq!(
        ended(&mut h),
        JobState::Succeeded {
            message: "ps4/firmware/9.00: 6 file(s) added to the store".into()
        }
    );
    assert!(has(&h, &atlas_ui::words::added("ps4", "9.00")));
    assert!(!has_button(&h, &format!("Cancel {adding}")));
    assert!(h.state().atlas.revision().0 > at.0);
    assert!(groups(&h).contains(&"ps4/firmware/9.00".to_string()));
}

#[test]
fn a_title_from_the_palette_and_a_refused_id_shows_at_its_field() {
    let mut h = over(Fake::stale());
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, atlas_ui::blocks::palette::FIELD_NAME)
        .type_text("Add a title");
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(!h.state().palette.open);
    assert!(
        has(&h, atlas_ui::words::TITLE_TITLE),
        "the palette did not run it"
    );
    type_into(&mut h, "title directory", "../apps");
    type_into(&mut h, "corpus id", "NOT AN ID");
    button(&mut h, atlas_ui::words::COPY_INTO_STORE);
    assert!(has(
        &h,
        "\"NOT AN ID\" is not a corpus id: a title id (CUSA03173) or lower-case letters, digits and -"
    ));
    type_into(&mut h, "corpus id", "tinyapps");
    button(&mut h, atlas_ui::words::COPY_INTO_STORE);
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    assert!(groups(&h).contains(&"ps4/callers/tinyapps".to_string()));
    // Control: a panel cancelled starts nothing.
    let mut h = over(Fake::stale());
    support::command(&mut h, "Add a title to the store…");
    assert!(has(&h, atlas_ui::words::TITLE_TITLE));
    button(&mut h, atlas_ui::words::CANCEL);
    assert!(!has(&h, atlas_ui::words::TITLE_TITLE));
    assert!(h.state().jobs.progress().is_none());
    assert!(h.state().jobs.form.is_none());
}

#[test]
fn a_library_measured_in_its_row_cancelled_changes_nothing_and_run_to_its_end_opens() {
    let mut h = over(Fake::stale().paced(30));
    assert!(has(&h, atlas_ui::words::NOT_MEASURED));
    let at = h.state().atlas.revision();
    button(&mut h, "Measure libSceTinyCaller");
    assert!(
        has(&h, atlas_ui::words::MEASURING),
        "not running in its row"
    );
    assert!(has_button(&h, "Cancel measuring libSceTinyCaller"));
    screen_answers(&mut h);
    button(&mut h, "Cancel measuring libSceTinyCaller");
    assert_eq!(ended(&mut h), JobState::Cancelled);
    assert!(!has_button(&h, "Retry finishing ps4 9.00"));
    assert!(has(
        &h,
        &atlas_ui::words::measure_failed(atlas_ui::words::CANCELLED)
    ));
    assert_eq!(h.state().atlas.revision(), at, "a cancelled job bumped it");
    assert_eq!(project(&h).unmeasured, vec!["libSceTinyCaller".to_string()]);
    // Control: not cancelled, it measures the library: its row says so, with Open.
    button(&mut h, "Measure libSceTinyCaller");
    shot(&mut h, "job-measure-running");
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    assert!(h.state().atlas.revision().0 > at.0);
    assert!(project(&h).unmeasured.is_empty());
    assert!(has(&h, atlas_ui::words::MEASURED));
    assert!(!has_button(&h, "Measure libSceTinyCaller"));
    // Its Open asks the library to open, as the table's does (the stale recording holds no list of
    // it: refused beside the table), and the row is put away.
    button(&mut h, "Open libSceTinyCaller");
    h.run_steps(4);
    let opened = h.state().sel.function.as_ref().map(|f| f.library.clone());
    let refused = h.state().project.library_refused.clone().map(|(l, _)| l);
    assert!(
        opened.as_deref() == Some("libSceTinyCaller")
            || refused.as_deref() == Some("libSceTinyCaller"),
        "{opened:?} {refused:?}"
    );
    assert!(h.state().jobs.ended.is_none());
}

#[test]
fn a_library_of_the_store_not_measured_shows_measure_in_its_row() {
    let mut h = over(Fake::stale());
    assert!(!has_button(&h, "Open libSceTinyCaller"));
    assert!(has_button(&h, "Measure libSceTinyCaller"));
    shot(&mut h, "job-project-unmeasured");
    // Control: tiny's project, every library of its store measured, offers no Measure.
    let h = over(Fake::tiny());
    assert!(!h.query_all_by_label_contains("Measure lib").any(|_| true));
    assert!(!has(&h, atlas_ui::words::NOT_MEASURED));
}

#[test]
fn library_measure_from_the_menu_is_refused_for_its_row_never_in_a_window() {
    // The library looked at is libSceTiny, which the recording never measures: the refusal is
    // kept for its row, and nothing starts.
    let mut h = over(Fake::stale());
    support::command(&mut h, "Measure this library");
    assert!(h.state().shown(Tab::Project));
    let refused = h
        .state()
        .jobs
        .refused
        .clone()
        .expect("the refusal is kept for the row");
    assert!(
        matches!(refused.0, atlas_api::Job::Measure { ref library, .. } if library == "libSceTiny")
    );
    assert!(h.state().jobs.progress().is_none());
    // Control: the row of a library of the store starts its own.
    button(&mut h, "Measure libSceTinyCaller");
    assert!(h.state().jobs.progress().is_some());
}

#[test]
fn the_digest_card_s_regenerate_runs_in_it_and_the_card_says_when_it_is_current() {
    let card = |h: &Harness<'_, AtlasUi>| has(h, atlas_ui::words::DIGEST_TITLE);
    let mut h = over(Fake::stale().paced(30));
    assert!(card(&h));
    // The notes bar is Project's card here: said once.
    assert!(!h
        .query_all_by_label_contains("note: the data was made with measuring digest")
        .any(|_| true));
    // Its precise words, one click away.
    let digest = "the data was made with measuring digest";
    assert!(!h.query_all_by_label_contains(digest).any(|_| true));
    button(&mut h, atlas_ui::words::DIGEST_SHOW);
    assert!(h.query_all_by_label_contains(digest).any(|_| true));
    shot(&mut h, "job-digest-note");
    button(&mut h, atlas_ui::words::REGENERATE);
    assert!(
        has(&h, atlas_ui::words::REGENERATING),
        "not running in its card"
    );
    assert!(has_button(&h, "Cancel regenerating"));
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    assert!(has(&h, atlas_ui::words::REGENERATED));
    assert!(!card(&h), "the card stayed after Regenerate");
    assert!(!has_button(&h, atlas_ui::words::REGENERATE));
    // Control: tiny's Regenerate fails (no image of its store exports libSceTinyOuter): the
    // project is as it was, the card says why, and Regenerate stays.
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
    button(&mut h, atlas_ui::words::REGENERATE);
    assert!(matches!(ended(&mut h), JobState::Failed { .. }));
    assert!(!has_button(&h, "Retry finishing ps4 9.00"));
    let failed =
        atlas_ui::words::plain("the run failed: measured/ and orbatlas.toml are kept as they were");
    assert!(has(&h, &atlas_ui::words::regenerate_failed(&failed)));
    assert_eq!(h.state().atlas.revision(), at);
    assert!(card(&h), "a failed run took the card away");
    assert!(has_button(&h, atlas_ui::words::REGENERATE));
}

/// A job started from the notes bar of another workspace shows Project, where its row is.
#[test]
fn a_job_started_from_the_notes_strip_shows_its_row_in_project() {
    // ATL-55.11: no notes bar. What opening noticed is a strip that leads to Project, whose card
    // has the job that sets it right.
    let mut app = AtlasUi::new(Box::new(Fake::stale().paced(30)));
    app.show_tab(Tab::Code);
    let mut h = harness_of(app);
    h.run_steps(2);
    assert!(!h.state().shown(Tab::Project));
    button(&mut h, atlas_ui::words::OPEN_PROJECT);
    assert!(
        h.state().shown(Tab::Project),
        "the strip did not lead to Project"
    );
    button(&mut h, atlas_ui::words::REGENERATE);
    assert!(h.state().shown(Tab::Project), "its row is not shown");
    assert!(has(&h, atlas_ui::words::REGENERATING));
    // Control: nothing started, the bar's workspace stays.
    let mut app = AtlasUi::new(Box::new(Fake::stale()));
    app.show_tab(Tab::Code);
    let h = harness_of(app);
    assert!(!h.state().shown(Tab::Project));
}

/// ATL-59.26 (board `ProjectDialogs`, "Read from the dump"): a dump whose firmware the firmware
/// table states is read whole, platform and firmware, and Copy asks for the job with them, no field
/// typed but the folder. The dump's answer is the test's own (tiny's dump carries what no row
/// states); the job is the recording's. The control is the test above: a firmware not read is
/// asked.
#[test]
fn a_dump_read_whole_is_copied_with_what_it_says() {
    let mut r = Fake::stale().recording().clone();
    let read = r
        .dumps
        .iter_mut()
        .find(|d| d.dump == "../dump")
        .expect("the recording reads ../dump");
    read.firmware = Some("9.00".into());
    read.notes.clear();
    let mut h = over(Fake::new(r).paced(30));
    support::command(&mut h, "Add a firmware dump to the store…");
    type_into(&mut h, "dump directory", "../dump");
    assert!(has(
        &h,
        &atlas_ui::words::dump_read("ps4", Some("9.00"), 6, 444968)
    ));
    assert!(!has(&h, atlas_ui::words::FIRMWARE_NOT_READ));
    assert!(
        h.query_by_label("firmware").is_none(),
        "the firmware is asked"
    );
    shot(&mut h, "job-read-dump-whole");
    button(&mut h, atlas_ui::words::COPY_INTO_STORE);
    assert!(has(&h, &atlas_ui::words::adding("ps4", "9.00")), "no row");
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    assert!(groups(&h).contains(&"ps4/firmware/9.00".to_string()));
}

#[test]
fn project_shows_the_firmware_note_and_without_it_shows_none() {
    let show = |fake: Fake| {
        let mut app = AtlasUi::new(Box::new(fake));
        app.show_tab(Tab::Project);
        let mut h = Harness::builder()
            .with_size(support::SIZE)
            .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
        h.run_steps(4);
        h
    };
    let note = "ps5/firmware/8.00: no row of the firmware table confirms the firmware given";
    let mut recording = Fake::tiny().recording().clone();
    recording.project.as_mut().unwrap().notes.push(note.into());
    let h = show(Fake::new(recording));
    assert!(has(&h, &atlas_ui::words::plain(note)));
    let control = show(Fake::tiny());
    assert!(!has(&control, &atlas_ui::words::plain(note)));
}

#[test]
fn a_retained_firmware_result_can_be_finished_from_its_row_after_save_recovers() {
    let refusal = atlas_api::Refusal::Refused {
        field: None,
        why: "notes not saved (orbatlas.toml is read only); retry finishing the job".into(),
    };
    let mut h = over(Fake::stale().refusing_firmware_finishes([refusal.clone(), refusal]));
    support::command(&mut h, "Add a firmware dump to the store…");
    type_into(&mut h, "dump directory", "../dump");
    type_into(&mut h, "firmware", "9.00");
    let at = h.state().atlas.revision();
    button(&mut h, atlas_ui::words::COPY_INTO_STORE);
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    assert!(h
        .query_all_by_label_contains(
            "notes not saved (orbatlas.toml is read only); retry finishing the job"
        )
        .next()
        .is_some());
    let id = h
        .state()
        .jobs
        .pending
        .first()
        .unwrap()
        .retry
        .expect("retained ID");
    assert_eq!(h.state().atlas.revision(), at);
    assert!(!groups(&h).contains(&"ps4/firmware/9.00".into()));
    button(&mut h, "Retry finishing ps4 9.00");
    assert_eq!(h.state().jobs.pending.first().unwrap().retry, Some(id));
    assert_eq!(h.state().atlas.revision(), at);
    // Write access restored: this finishes the same result, without another add.
    button(&mut h, "Retry finishing ps4 9.00");
    assert!(h.state().jobs.ended.as_ref().unwrap().finished.is_ok());
    assert!(h.state().jobs.ended.as_ref().unwrap().retry.is_none());
    assert!(h.state().atlas.revision().0 > at.0);
    assert!(groups(&h).contains(&"ps4/firmware/9.00".into()));
    assert!(has(&h, &atlas_ui::words::added("ps4", "9.00")));
    assert!(!has_button(&h, "Retry finishing ps4 9.00"));

    // Control: no save refusal needs no retry action.
    let mut h = over(Fake::stale());
    assert!(!has_button(&h, "Retry finishing ps4 9.00"));
    support::command(&mut h, "Add a firmware dump to the store…");
    type_into(&mut h, "dump directory", "../dump");
    type_into(&mut h, "firmware", "9.00");
    button(&mut h, atlas_ui::words::COPY_INTO_STORE);
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    assert!(groups(&h).contains(&"ps4/firmware/9.00".into()));
    assert!(!has_button(&h, "Retry finishing ps4 9.00"));
}

#[test]
fn a_pending_firmware_finish_survives_another_job_and_applies_only_once() {
    for blocked in [true, false] {
        let refusal = atlas_api::Refusal::Refused {
            field: None,
            why: "notes not saved; retry finishing the job".into(),
        };
        let fake = Fake::stale().refusing_firmware_finishes(blocked.then_some(refusal));
        let mut app = AtlasUi::new(Box::new(fake));
        app.show_tab(Tab::Project);
        let mut h = Harness::builder()
            .with_size(support::SIZE)
            .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
        h.run_steps(4);
        support::command(&mut h, "Add a firmware dump to the store…");
        type_into(&mut h, "dump directory", "../dump");
        type_into(&mut h, "firmware", "9.00");
        button(&mut h, atlas_ui::words::COPY_INTO_STORE);
        assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
        let id = h.state().jobs.pending.first().and_then(|e| e.retry);
        assert_eq!(id.is_some(), blocked);
        assert_eq!(has_button(&h, "Retry finishing ps4 9.00"), blocked);
        button(&mut h, "Measure libSceTinyCaller");
        assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
        assert_eq!(h.state().jobs.pending.first().and_then(|e| e.retry), id);
        assert_eq!(has_button(&h, "Retry finishing ps4 9.00"), blocked);
        if let Some(id) = id {
            let at = h.state().atlas.revision();
            button(&mut h, "Retry finishing ps4 9.00");
            assert!(h.state().jobs.pending.is_empty());
            assert_eq!(h.state().atlas.revision().0, at.0 + 1);
            assert!(groups(&h).contains(&"ps4/firmware/9.00".into()));
            assert!(has(&h, &atlas_ui::words::added("ps4", "9.00")));
            assert!(!has_button(&h, "Retry finishing ps4 9.00"));
            let at = h.state().atlas.revision();
            assert!(h.state_mut().atlas.finish_job(id).is_err());
            assert_eq!(h.state().atlas.revision(), at, "applied twice");
        }
    }
}
