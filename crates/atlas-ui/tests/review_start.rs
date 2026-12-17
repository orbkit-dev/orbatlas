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

#[test]
fn completed_review_clears_stale_progress_and_cancellation_with_running_and_cancelled_controls() {
    use atlas_api::Job;
    for cancel in [false, true] {
        let mut app = AtlasUi::new(Box::new(Fake::review().paced(20)));
        app.show_tab(Tab::Review);
        // This is the old status strip that used to outlive a different review.
        app.status = Some(words::CANCELLED.into());
        let mut h = Harness::builder()
            .with_size(egui::vec2(1440.0, 900.0))
            .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
        h.run_steps(3);
        assert!(h.query_by_label(words::CANCELLED).is_some());
        // Start through the ordinary job path, as the queue does.
        let app = h.state_mut();
        app.jobs.start(
            app.atlas.as_mut(),
            Job::Review {
                pr: "pr/name".into(),
            },
            &mut app.status,
        );
        h.run_steps(3);
        assert!(h.state().jobs.running());
        assert!(h
            .state()
            .status
            .as_ref()
            .is_some_and(|s| s.contains("reviewing")));
        assert!(h.query_all_by_label_contains("reviewing").next().is_some());
        if cancel {
            h.state_mut().jobs.cancel();
        }
        for _ in 0..400 {
            h.run_steps(1);
            if h.state().jobs.ended.is_some() {
                break;
            }
        }
        h.run_steps(4);
        let ended = h.state().jobs.ended.as_ref().expect("the job ended");
        if cancel {
            // Control: a cancelled job still says so; it did not finish a review.
            assert_eq!(ended.progress.state, JobState::Cancelled);
            assert!(h
                .query_all_by_label_contains(words::CANCELLED)
                .next()
                .is_some());
        } else {
            assert!(ended.finished.is_ok());
            assert!(h.state().status.is_none());
            assert!(h
                .query_all_by_label_contains(words::CANCELLED)
                .next()
                .is_none());
            assert!(h.query_all_by_label_contains("reviewing").next().is_none());
            assert!(h
                .query_all_by_label_contains(&words::reviewing("pr/name"))
                .next()
                .is_none());
        }
    }
}

#[test]
fn a_new_review_result_replaces_an_older_cancelled_queue_row_with_absent_result_control() {
    use atlas_api::{Job, JobProgress};
    use atlas_ui::views::jobs::Ended;
    for result in [false, true] {
        let mut recording = Fake::review().recording().clone();
        if result {
            recording.review = recording.jobs.iter().find_map(|(job, answer)| {
                matches!(job, Job::Review { pr } if pr == "pr/name")
                    .then(|| answer.as_ref().unwrap().review.clone().unwrap())
            });
        }
        let mut app = AtlasUi::new(Box::new(Fake::new(recording)));
        app.show_tab(Tab::Review);
        app.status = Some(format!("{}…", Job::ReviewChanges.words()));
        app.jobs.ended = Some(Ended {
            retry: None,
            progress: JobProgress {
                job: Job::ReviewChanges,
                state: JobState::Cancelled,
                done: 0,
                total: None,
                lines: vec![],
            },
            finished: Err("cancelled".into()),
        });
        let mut h = Harness::builder()
            .with_size(egui::vec2(1440.0, 900.0))
            .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
        h.run_steps(6);
        assert_eq!(h.state().jobs.ended.is_none(), result);
        assert_eq!(h.state().status.is_none(), result);
        assert_eq!(
            h.query_all_by_label_contains(words::CANCELLED)
                .next()
                .is_none(),
            result
        );
        assert_eq!(
            h.query_all_by_label_contains("reviewing what you changed")
                .next()
                .is_none(),
            result
        );
    }
}
