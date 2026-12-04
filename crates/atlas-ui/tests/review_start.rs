//! Review's request and job loop over the fake, without a renderer or GPU.

use atlas_api::JobState;
use atlas_fake::Fake;
use atlas_ui::{words, AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

#[test]
fn a_review_requested_over_the_fake_starts_and_ends_in_the_normal_window() {
    for missing in [false, true] {
        let mut recording = Fake::review().recording().clone();
        if missing {
            // Control: an unrecorded job is refused; no successful review is manufactured.
            recording.jobs.retain(
                |(job, _)| !matches!(job, atlas_api::Job::Review { pr } if pr == "pr/name"),
            );
        }
        let mut app = AtlasUi::new(Box::new(Fake::new(recording).paced(4)));
        app.show_tab(Tab::Review);
        let mut h = Harness::builder()
            .with_size(egui::vec2(1440.0, 900.0))
            .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
        h.run_steps(3);
        h.get_by_role_and_label(Role::Button, words::REVIEW_ONE)
            .click();
        h.run_steps(3);
        let field = h.get_by_role_and_label(Role::TextInput, words::REVIEW_FIELD);
        field.click();
        h.run_steps(1);
        h.get_by_role_and_label(Role::TextInput, words::REVIEW_FIELD)
            .type_text("pr/name");
        h.run_steps(3);
        assert_eq!(
            h.get_by_role_and_label(Role::TextInput, words::REVIEW_FIELD)
                .value()
                .as_deref(),
            Some("pr/name")
        );
        let start = h.get_by_role_and_label(Role::Button, words::REVIEW_START);
        assert!(
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))
                .contains_rect(start.rect()),
            "Review it is outside the window: {:?}",
            start.rect()
        );
        start.click();
        for _ in 0..400 {
            h.run_steps(1);
            if h.state().jobs.ended.is_some() {
                break;
            }
        }
        if missing {
            assert!(h.state().jobs.ended.is_none());
            assert!(h.query_by_label_contains("not recorded").is_some());
        } else {
            let ended = h.state().jobs.ended.as_ref().expect("pr/name ends");
            assert!(matches!(ended.progress.state, JobState::Succeeded { .. }));
            assert!(ended.finished.is_ok(), "{:?}", ended.finished);
            assert!(h
                .query_by_role_and_label(Role::Button, words::TAB_C)
                .is_some());
        }
    }
}
