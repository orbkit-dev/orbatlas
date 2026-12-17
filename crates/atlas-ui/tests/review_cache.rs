//! External PR state is revalidated at the same local revision, in both cache modes.
mod support;

use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use atlas_api::{Atlas, Job, Refusal, StartJob};
use atlas_fake::{Fake, ReviewRecord};
use atlas_ui::cache::Cached;
use atlas_ui::{words, AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::probe::Probe;
use support::time::{drain, Driver};

#[test]
fn refresh_reasks_external_publications_corrections_and_closures_at_the_same_revision() {
    for background in [false, true] {
        let published = Fake::review()
            .recording()
            .pull_requests
            .clone()
            .unwrap()
            .unwrap();
        let external = Arc::new(Mutex::new(Vec::new()));
        let (mut probe, _) = Probe::new(Fake::review());
        probe.pulls = Some(external.clone());
        let cached = if background {
            Cached::background(Box::new(probe), None, Duration::ZERO)
        } else {
            Cached::inline(Box::new(probe))
        };
        let views = cached.views();
        let at = cached.revision();
        let query = || {
            let start = Instant::now();
            loop {
                views.frame();
                let got = cached.pull_requests(at);
                views.drawn();
                match got {
                    Err(atlas_api::Refusal::Loading)
                        if start.elapsed() < Duration::from_secs(10) =>
                    {
                        std::thread::yield_now()
                    }
                    answer => break answer.unwrap(),
                }
            }
        };
        assert!(query().is_empty());
        *external.lock().unwrap() = published.clone();
        // Control: merely drawing again keeps the answer, since no local edit occurred.
        assert!(query().is_empty());
        views.refresh_pull_requests();
        assert_eq!(query(), published);
        let mut corrected = published.clone();
        corrected[0].pull_request.head = "synthetic-corrected-head".into();
        corrected[0].functions[0].head = "synthetic-corrected-function".into();
        *external.lock().unwrap() = corrected.clone();
        assert_eq!(query(), published);
        views.refresh_pull_requests();
        assert_eq!(query(), corrected);
        external.lock().unwrap().clear();
        assert_eq!(query(), corrected);
        views.refresh_pull_requests();
        assert!(query().is_empty());
        assert_eq!(cached.revision(), at);
    }
}

#[test]
fn refresh_during_an_in_flight_list_discards_the_older_answer() {
    for refresh in [true, false] {
        let external = Arc::new(Mutex::new(Vec::new()));
        let (mut probe, driver) = Driver::new(Fake::review(), atlas_ui::cache::CHEAP * 2);
        driver.hold();
        probe.pulls = Some(external.clone());
        let cached = driver.cached(probe);
        let views = cached.views();
        let at = cached.revision();
        views.frame();
        assert!(matches!(
            cached.pull_requests(at),
            Err(atlas_api::Refusal::Loading)
        ));
        views.drawn();
        driver.wait_started("pull_requests", 1);
        let published = Fake::review()
            .recording()
            .pull_requests
            .clone()
            .unwrap()
            .unwrap();
        *external.lock().unwrap() = published.clone();
        if refresh {
            views.refresh_pull_requests();
        }
        // Queue the replacement while the older reply is definitely still in flight.
        assert!(matches!(
            cached.pull_requests(at),
            Err(atlas_api::Refusal::Loading)
        ));
        driver.release();
        drain(&views);
        // Control: without Refresh the older in-flight reply remains the cached answer.
        let expected = if refresh { published } else { Vec::new() };
        assert_eq!(cached.pull_requests(at).unwrap(), expected);
    }
}

fn recorded(pr: &str) -> ReviewRecord {
    Fake::review()
        .recording()
        .jobs
        .iter()
        .find_map(|(job, answer)| {
            matches!(job, Job::Review { pr: name } if name == pr)
                .then(|| answer.as_ref().unwrap().review.clone().unwrap())
        })
        .unwrap()
}

fn wait_for<T>(mut query: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(answer) = query() {
            return answer;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "reply not received"
        );
        std::thread::yield_now();
    }
}

#[test]
fn function_lists_keep_answers_only_for_the_same_review_and_head() {
    for changed in ["pr", "head", "neither"] {
        let mut recording = Fake::review().recording().clone();
        let before = recorded("pr/name");
        let mut after = before.clone();
        match changed {
            "pr" => after.review.pr = "synthetic-other-review".into(),
            "head" => after.review.head = "synthetic-corrected-head".into(),
            _ => {}
        }
        after.functions.as_mut().unwrap()[0].name = "sceSyntheticCorrected".into();
        let job = Job::Review {
            pr: after.review.pr.clone(),
        };
        let (_, reply) = recording
            .jobs
            .iter()
            .find(|(job, _)| matches!(job, Job::Review { pr } if pr == "pr/name"))
            .unwrap();
        let mut reply = reply.clone().unwrap();
        reply.progress.job = job.clone();
        reply.review = Some(after.clone());
        recording.jobs = vec![(job.clone(), Ok(reply))];
        recording.review = Some(before.clone());
        let (release, replies) = mpsc::channel();
        let (mut probe, _) = Probe::new(Fake::new(recording));
        probe.reply = Some(("review_functions", Mutex::new(replies)));
        release.send(()).unwrap();
        let mut cached = Cached::background(Box::new(probe), None, Duration::ZERO);
        let views = cached.views();
        let at = cached.revision();
        assert_eq!(
            wait_for(|| {
                views.frame();
                let answer = cached.review_functions(at).ok();
                views.drawn();
                answer
            }),
            before.functions.unwrap()
        );
        let started = cached.start_job(StartJob { against: at, job }).unwrap();
        wait_for(|| {
            (!matches!(started.watch.progress().state, atlas_api::JobState::Running)).then_some(())
        });
        cached.finish_job(started.id).unwrap();
        let at = cached.revision();
        wait_for(|| {
            views.frame();
            let answer = cached.review(at).ok().filter(|r| r == &after.review);
            views.drawn();
            answer
        });
        views.frame();
        let pending = cached.review_functions(at);
        views.drawn();
        if changed == "neither" {
            // Control: an edit of the same review/head still shows its earlier answer.
            assert_ne!(pending.unwrap(), after.functions.clone().unwrap());
        } else {
            assert_eq!(pending, Err(Refusal::Loading), "changed {changed}");
        }
        release.send(()).unwrap();
        wait_for(|| {
            views.frame();
            let answer = cached
                .review_functions(at)
                .ok()
                .filter(|f| Some(f) == after.functions.as_ref());
            views.drawn();
            answer
        });
    }
}

#[test]
fn switching_reviews_keeps_the_requested_function_until_its_delayed_list_arrives() {
    for explicit in [true, false] {
        let mut recording = Fake::review().recording().clone();
        let before = recorded("pr/name");
        let mut after = recorded("pr/annotations");
        let first = after.functions.as_mut().unwrap().first_mut().unwrap();
        first.id.function.function = "synthetic-first-in-review-b".into();
        first.name = "sceSyntheticFirst".into();
        let mut second = first.clone();
        second.id.function.function = "synthetic-requested-in-review-b".into();
        second.name = "sceSyntheticRequested".into();
        let first = first.clone();
        after.functions.as_mut().unwrap().push(second.clone());
        let detail = after.function_details[0].1.clone().unwrap();
        after.function_details = [
            (&first, "first function C"),
            (&second, "requested function C"),
        ]
        .into_iter()
        .map(|(function, text)| {
            let mut detail = detail.clone();
            detail.after_c = vec![atlas_api::CodeLine {
                tokens: vec![atlas_api::Token {
                    text: text.into(),
                    kind: atlas_api::TokenKind::Syntax,
                    said: None,
                    subject: None,
                    value: None,
                }],
                calls: vec![],
                addresses: vec![],
            }];
            detail.c_rows = vec![atlas_api::ComparedLine {
                here: None,
                there: Some(text.into()),
                differs: true,
            }];
            (function.id.clone(), Ok(detail))
        })
        .collect();
        for (job, reply) in &mut recording.jobs {
            if matches!(job, Job::Review { pr } if pr == &after.review.pr) {
                reply.as_mut().unwrap().review = Some(after.clone());
            }
        }
        let pulls = recording.pull_requests.as_mut().unwrap().as_mut().unwrap();
        pulls.retain(|p| p.pull_request.pr == after.review.pr);
        pulls[0].functions = after.functions.clone().unwrap();
        let request =
            words::pull_request_title(&pulls[0].pull_request.pr, &pulls[0].pull_request.title);
        let before_decision = words::function_decision(
            &before.functions.as_ref().unwrap()[0].name,
            &atlas_api::ReviewMark::Unread,
        );
        recording.review = Some(before);
        let (release, replies) = mpsc::channel();
        let (mut probe, _) = Probe::new(Fake::new(recording));
        probe.reply = Some(("review_functions", Mutex::new(replies)));
        let order = probe.order.clone();
        release.send(()).unwrap();
        let mut app = AtlasUi::in_background(Box::new(probe), None, Duration::ZERO);
        app.show_tab(Tab::Review);
        let mut h = Harness::builder()
            .with_size(egui::vec2(1440.0, 900.0))
            .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
        wait_for(|| {
            h.run_steps(1);
            (h.query_by_label(&before_decision).is_some()
                && h.query_by_role_and_label(Role::Button, &request).is_some())
            .then_some(())
        });
        let target = if explicit {
            words::review_function_row(&second)
        } else {
            request
        };
        h.get_by_role_and_label(Role::Button, &target).click();
        wait_for(|| {
            h.run_steps(1);
            (order
                .lock()
                .unwrap()
                .iter()
                .filter(|q| **q == "review_functions")
                .count()
                == 2)
                .then_some(())
        });
        // The worker is waiting for our release: A's successful list must not initialize B.
        assert_eq!(
            h.state().atlas.review_functions(h.state().atlas.revision()),
            Err(Refusal::Loading)
        );
        release.send(()).unwrap();
        let selected = if explicit { &second } else { &first };
        let decision = words::function_decision(&selected.name, &selected.mark);
        wait_for(|| {
            h.run_steps(1);
            h.query_by_label(&decision).is_some().then_some(())
        });
        assert!(h
            .query_by_role_and_label(Role::Button, words::REVIEW_OK)
            .is_some());
        assert!(h
            .query_by_role_and_label(Role::Button, words::REVIEW_RETURN)
            .is_some());
        // Control: opening B itself defaults to its first function, rather than the requested one.
        assert_eq!(
            h.query_by_label(&words::function_decision(&second.name, &second.mark))
                .is_some(),
            explicit
        );
        // Complete after-C is visible directly for the selected function.
        let text = if explicit {
            "requested function C"
        } else {
            "first function C"
        };
        wait_for(|| {
            h.run_steps(1);
            h.query_by_label_contains(text).is_some().then_some(())
        });
        let other = if explicit {
            "first function C"
        } else {
            "requested function C"
        };
        assert!(h.query_by_label_contains(other).is_none());
        assert!(h.query_by_label(&before_decision).is_none());
    }
}
