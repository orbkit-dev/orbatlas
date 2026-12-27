//! External PR state is revalidated at the same local revision, in both cache modes.
mod support;

use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use atlas_api::{Atlas, Job, KnownPullRequests, Refusal, StartJob};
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

/// atl-107.65: a function of the review still being read is loading and asked again, and the
/// worker answers others meanwhile. The control: read, it is answered, once.
#[test]
fn a_function_not_read_yet_holds_no_other_query() {
    let ready = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let reviewed = recorded("pr/name");
    let mut recording = Fake::review().recording().clone();
    recording.review = Some(reviewed.clone());
    let (mut probe, _) = Probe::new(Fake::new(recording));
    probe.ready = Some(ready.clone());
    let order = probe.order.clone();
    let cached = Cached::background(Box::new(probe), None, Duration::ZERO);
    let views = cached.views();
    let at = cached.revision();
    let id = reviewed.functions.unwrap()[0].id.clone();
    let count = |name: &str| order.lock().unwrap().iter().filter(|q| **q == name).count();
    wait_for(|| {
        views.frame();
        let after = cached.review_function_after(at, &id);
        views.drawn();
        assert_eq!(after, Err(Refusal::Loading));
        (count("review_ready") > 2).then_some(())
    });
    assert_eq!(count("review_function_after"), 0);
    wait_for(|| {
        views.frame();
        let _ = cached.review_function_after(at, &id);
        let review = cached.review(at).ok();
        views.drawn();
        review
    });
    ready.store(true, std::sync::atomic::Ordering::SeqCst);
    wait_for(|| {
        views.frame();
        let after = cached.review_function_after(at, &id).ok();
        views.drawn();
        after
    });
    assert_eq!(count("review_function_after"), 1);
}

/// atl-107.65: a function whose C or callers could not be read is asked again when it is opened again, not
/// while it is shown. The control: one that was read is asked once.
#[test]
fn a_c_that_could_not_be_read_is_asked_again_when_opened_again() {
    for unread in [true, false] {
        let mut reviewed = recorded("pr/name");
        if unread {
            let detail = reviewed.function_details[0].1.as_mut().unwrap();
            detail.c_unread = vec![atlas_api::ReviewSide::After];
            reviewed.function_callers[0].1 = Err(Refusal::NotFound {
                why: atlas_api::words::REVIEW_READ_FAILED.into(),
            });
        }
        let mut recording = Fake::review().recording().clone();
        recording.review = Some(reviewed.clone());
        let (probe, _) = Probe::new(Fake::new(recording));
        let order = probe.order.clone();
        let cached = Cached::background(Box::new(probe), None, Duration::ZERO);
        let views = cached.views();
        let at = cached.revision();
        let id = reviewed.functions.unwrap()[0].id.clone();
        let count = || {
            let order = order.lock().unwrap();
            let asked = |of: &str| order.iter().filter(|q| **q == of).count();
            (asked("review_function_after"), asked("review_call_sites"))
        };
        let shown = || {
            wait_for(|| {
                views.frame();
                let after = cached.review_function_after(at, &id).ok();
                let callers = cached.review_call_sites(at, &id);
                views.drawn();
                after.filter(|_| callers != Err(Refusal::Loading))
            });
        };
        for _ in 0..10 {
            shown();
        }
        assert_eq!(count(), (1, 1));
        for _ in 0..4 {
            views.frame();
            views.drawn();
        }
        shown();
        let again = 1 + usize::from(unread);
        assert_eq!(count(), (again, again));
    }
}

/// atl-107.65: the list of pull requests takes as long as the host and their histories do, and the
/// window is held by none of it: a review job starts, ends and is shown while the list is read.
/// The control: a backend that answers the whole list alone holds the job's end until it has.
#[test]
fn a_review_ends_and_is_shown_while_the_list_of_pull_requests_is_slow() {
    for whole in [false, true] {
        let (mut probe, driver) = Driver::new(Fake::review(), Duration::ZERO);
        driver.hold_query("pull_requests");
        if !whole {
            probe.known = Some(Arc::new(Mutex::new(KnownPullRequests {
                pulls: Vec::new(),
                asking: true,
            })));
        }
        let cached = Cached::background(Box::new(probe), None, Duration::ZERO);
        let views = cached.views();
        let mut at = cached.revision();
        let mut cached = cached;
        let job = Job::Review {
            pr: "pr/name".into(),
        };
        let started = cached.start_job(StartJob { against: at, job }).unwrap();
        wait_for(|| started.watch.progress().state.ended().then_some(()));
        let list = if whole {
            "pull_requests"
        } else {
            "pull_requests_known"
        };
        wait_for(|| {
            views.frame();
            let _ = cached.pull_requests(at);
            views.drawn();
            (driver.started(list) > 0).then_some(())
        });
        let (told, ended) = mpsc::channel();
        let finishing = std::thread::spawn(move || {
            let finished = cached.finish_job(started.id);
            told.send(()).unwrap();
            finished.unwrap();
            cached
        });
        let held = ended.recv_timeout(Duration::from_millis(500)).is_err();
        assert_eq!(held, whole, "the job's end waits for the list");
        if whole {
            driver.release();
        }
        let cached = finishing.join().unwrap();
        at = cached.revision();
        let shown = wait_for(|| {
            views.frame();
            let review = cached.review(at).ok();
            views.drawn();
            review
        });
        assert_eq!(shown.pr, "pr/name");
    }
}

/// The window over the same slow list: it names each pull request with its functions said to be
/// not read, goes on drawing while a review job runs and ends, and shows that review.
#[test]
fn the_window_draws_while_the_list_is_slow_and_a_review_ends() {
    // A window that waits for the list is stuck in a frame: its thread is not waited for.
    let (told, drawn) = mpsc::channel();
    let window = std::thread::spawn(move || {
        draws_while_the_list_is_slow();
        let _ = told.send(());
    });
    match drawn.recv_timeout(Duration::from_secs(60)) {
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("the window waits for the list"),
        _ => window
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e)),
    }
}

fn draws_while_the_list_is_slow() {
    let mut fake = Fake::tiny().recording().clone();
    let reviews = Fake::review().recording().clone();
    let mut pulls = reviews.pull_requests.clone().unwrap().unwrap();
    for pull in &mut pulls {
        pull.functions.clear();
        pull.functions_pending = true;
        pull.pull_request.branch = "synthetic-branch".into();
    }
    let whole = reviews.pull_requests.clone().unwrap().unwrap();
    fake.project = reviews.project;
    fake.jobs = reviews.jobs;
    fake.review = None;
    let (mut probe, driver) = Driver::new(Fake::new(fake).paced(4), Duration::ZERO);
    driver.hold_query("pull_requests");
    let known = Arc::new(Mutex::new(KnownPullRequests {
        pulls,
        asking: false,
    }));
    probe.known = Some(known.clone());
    let mut app = AtlasUi::in_background(Box::new(probe), None, Duration::ZERO);
    app.show_tab(atlas_ui::Tab::Review);
    app.review_given = Some("pr/name".into());
    let mut h = egui_kittest::Harness::builder()
        .with_size((1440.0, 1500.0))
        .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
    wait_for(|| {
        h.run_steps(1);
        h.state().jobs.ended.is_some().then_some(())
    });
    wait_for(|| {
        h.run_steps(1);
        h.query_by_label("pull request pr/name").map(|_| ())
    });
    let unread = |h: &egui_kittest::Harness<'_, AtlasUi>| {
        h.query_all_by_label_contains(words::FUNCTIONS_NOT_READ)
            .count()
    };
    assert_eq!(unread(&h), whole.len() - 1, "each but the one reviewed");
    assert!(h.query_all_by_label_contains("synthetic-branch").count() > 0);
    // Control: once they are read the list says so no more, with no refresh asked for.
    known.lock().unwrap().pulls = whole;
    wait_for(|| {
        h.run_steps(1);
        (unread(&h) == 0).then_some(())
    });
}
