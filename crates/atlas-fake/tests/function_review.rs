// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use atlas_api::{Atlas, ReviewMark};
use atlas_fake::Fake;

#[test]
fn committed_model_path_is_replayed_with_model_only_control() {
    let mut recording = Fake::review().recording().clone();
    let review = recording
        .jobs
        .iter()
        .find_map(|(job, answer)| {
            matches!(job, atlas_api::Job::Review { pr } if pr == "pr/model-reading")
                .then(|| answer.as_ref().unwrap().review.clone().unwrap())
        })
        .unwrap();
    recording.review = Some(review);
    for escalated in [true, false] {
        if !escalated {
            for function in recording
                .review
                .as_mut()
                .unwrap()
                .functions
                .iter_mut()
                .flatten()
            {
                function.model_run.as_mut().unwrap().escalations.clear();
            }
        }
        let fake = Fake::new(recording.clone());
        let functions = fake.review_functions(fake.revision()).unwrap();
        assert_eq!(functions.len(), 1);
        let run = functions[0].model_run.as_ref().unwrap();
        assert_eq!(run.model, "example/model");
        let lines = atlas_api::words::model_run(run);
        assert_eq!(lines[0], "Chosen by example/model");
        if escalated {
            assert_eq!(lines[1..], [
                "Escalated from example/first: confidence 0.4 below 0.7",
                "Escalated from example/second: 2 refusals; last refused items: description, argument 1",
            ]);
        } else {
            assert_eq!(
                lines.len(),
                1,
                "removing the recorded path leaves only the model"
            );
        }
    }
}

#[test]
fn function_decisions_require_a_recorded_answer_and_keep_their_history() {
    let mut recording = Fake::review().recording().clone();
    let review = recording
        .jobs
        .iter()
        .find_map(|(_, j)| {
            j.as_ref().ok()?.review.as_ref().filter(|r| {
                r.functions
                    .as_ref()
                    .is_some_and(|functions| !functions.is_empty())
            })
        })
        .unwrap()
        .clone();
    let mut request = review
        .marks
        .iter()
        .find(|(m, a)| matches!(m.mark, ReviewMark::Returned { .. }) && a.is_ok())
        .unwrap()
        .0
        .clone();
    recording.review = Some(review);
    let mut fake = Fake::new(recording.clone());
    let before = fake.revision();
    request.against = before;
    fake.mark_review(request.clone()).unwrap();
    let functions = fake.review_functions(fake.revision()).unwrap();
    let function = functions.iter().find(|f| f.id == request.function).unwrap();
    assert_eq!(function.mark, request.mark);
    let listed = fake.pull_requests(fake.revision()).unwrap();
    let pull = listed
        .iter()
        .find(|p| p.pull_request.pr == request.pr)
        .unwrap();
    assert_eq!(
        pull.functions
            .iter()
            .find(|f| f.id == request.function)
            .unwrap()
            .mark,
        request.mark
    );
    assert_eq!(function.history.last().unwrap().mark, request.mark);
    assert!(matches!(
        fake.review_functions(before),
        Err(atlas_api::Refusal::Stale { .. })
    ));
    let started = fake
        .start_job(atlas_api::StartJob {
            against: fake.revision(),
            job: atlas_api::Job::Review {
                pr: request.pr.clone(),
            },
        })
        .unwrap();
    while !started.watch.progress().state.ended() {}
    fake.finish_job(started.id).unwrap();
    assert_eq!(
        fake.review_functions(fake.revision())
            .unwrap()
            .iter()
            .find(|f| f.id == request.function)
            .unwrap()
            .mark,
        request.mark
    );
    let detail = fake
        .review_function_detail(fake.revision(), &request.function)
        .unwrap();
    assert!(!detail.c_rows.is_empty());
    // Control: removing the recorded answer refuses the decision and leaves the function unread.
    recording.review.as_mut().unwrap().marks.clear();
    let mut missing = Fake::new(recording);
    request.against = missing.revision();
    assert!(missing.mark_review(request).is_err());
    assert!(missing
        .review_functions(missing.revision())
        .unwrap()
        .iter()
        .all(|f| f.mark == ReviewMark::Unread));
    let mut unrecorded = missing.recording().clone();
    unrecorded.review.as_mut().unwrap().functions = None;
    let unrecorded = Fake::new(unrecorded);
    assert!(unrecorded.review_functions(unrecorded.revision()).is_err());
}

#[test]
fn merging_replays_a_recorded_acceptance_only_after_every_function_is_ok() {
    let mut recording = Fake::review().recording().clone();
    let review = recording
        .jobs
        .iter()
        .find_map(|(_, j)| {
            j.as_ref()
                .ok()?
                .review
                .as_ref()
                .filter(|r| r.merges.iter().any(|m| m.answer.is_ok()))
        })
        .unwrap()
        .clone();
    recording.review = Some(review.clone());
    let mut fake = Fake::new(recording.clone());
    let merge = |fake: &Fake| atlas_api::MergeReview {
        against: fake.revision(),
        pr: review.review.pr.clone(),
        head: review.review.head.clone(),
    };
    assert!(fake
        .merge_review(merge(&fake))
        .unwrap_err()
        .to_string()
        .contains("not ok"));
    for function in review.functions.as_ref().unwrap() {
        fake.mark_review(atlas_api::MarkReview {
            against: fake.revision(),
            pr: review.review.pr.clone(),
            function: function.id.clone(),
            head: function.head.clone(),
            mark: ReviewMark::Ok,
        })
        .unwrap();
    }
    let before = fake.revision();
    fake.merge_review(merge(&fake)).unwrap();
    assert!(fake.review(fake.revision()).unwrap().merged);
    assert!(fake
        .pull_requests(fake.revision())
        .unwrap()
        .iter()
        .all(|p| p.pull_request.pr != review.review.pr));
    assert!(matches!(
        fake.review(before),
        Err(atlas_api::Refusal::Stale { .. })
    ));
    assert!(fake.merge_review(merge(&fake)).is_err());
    // Control: an absent recorded acceptance refuses instead of guessing that a merge succeeded.
    recording.review.as_mut().unwrap().merges.clear();
    let mut missing = Fake::new(recording);
    for function in review.functions.as_ref().unwrap() {
        missing
            .mark_review(atlas_api::MarkReview {
                against: missing.revision(),
                pr: review.review.pr.clone(),
                function: function.id.clone(),
                head: function.head.clone(),
                mark: ReviewMark::Ok,
            })
            .unwrap();
    }
    assert!(missing.merge_review(merge(&missing)).is_err());
    assert!(!missing.review(missing.revision()).unwrap().merged);
}

#[test]
fn a_name_review_finishes_without_waiting_for_the_pull_list_or_function_marks() {
    let mut recording = Fake::review().recording().clone();
    // These queries are independent of running and finishing the recorded job.
    recording.pull_requests = None;
    for (_, answer) in &mut recording.jobs {
        if let Ok(job) = answer {
            if let Some(review) = &mut job.review {
                review.marks.clear();
            }
        }
    }
    let job = atlas_api::Job::Review {
        pr: "pr/name".into(),
    };
    for pace in [1, 4] {
        let mut fake = Fake::new(recording.clone()).paced(pace);
        let at = fake.revision();
        let started = fake
            .start_job(atlas_api::StartJob {
                against: at,
                job: job.clone(),
            })
            .unwrap();
        // Bounded as the guide's frame loop is: a bad replay fails instead of hanging the suite.
        let ended = (0..400)
            .map(|_| started.watch.progress())
            .find(|p| p.state.ended())
            .expect("pr/name ends within 400 reads");
        assert!(matches!(ended.state, atlas_api::JobState::Succeeded { .. }));
        fake.finish_job(started.id).unwrap();
        assert_ne!(fake.revision(), at);
        assert_eq!(fake.review(fake.revision()).unwrap().pr, "pr/name");
        let functions = fake.review_functions(fake.revision()).unwrap();
        assert!(!functions.is_empty());
        assert!(fake
            .review_function_detail(fake.revision(), &functions[0].id)
            .is_ok());
    }
    // Control: removing the job answer refuses the start and leaves no result to show.
    recording.jobs.retain(|(j, _)| j != &job);
    let mut fake = Fake::new(recording);
    let at = fake.revision();
    assert!(matches!(
        fake.start_job(atlas_api::StartJob { against: at, job }),
        Err(atlas_api::Refusal::NotFound { .. })
    ));
    assert_eq!(fake.revision(), at);
    assert!(fake.review(at).is_err());
}

#[test]
fn review_choices_open_reasons_and_c_locations_replay_with_missing_detail_control() {
    let mut recording = Fake::review().recording().clone();
    let review = recording
        .jobs
        .iter()
        .find_map(|(job, answer)| {
            matches!(job, atlas_api::Job::Review { pr } if pr == "pr/annotations")
                .then(|| answer.as_ref().unwrap().review.clone().unwrap())
        })
        .unwrap();
    recording.review = Some(review);
    let fake = Fake::new(recording.clone());
    let functions = fake.review_functions(fake.revision()).unwrap();
    let row = &functions[0];
    assert_eq!(row.summary.locals, 1);
    assert!(row.open_items.is_some_and(|count| count > 0));
    let detail = fake
        .review_function_detail(fake.revision(), &row.id)
        .unwrap();
    let renamed = detail
        .renamed
        .iter()
        .find(|r| r.after == "review_counter")
        .unwrap();
    let choice = &detail.choices[renamed.choice];
    assert!(matches!(
        choice.kind,
        atlas_api::ReviewChoiceKind::Local { .. }
    ));
    assert!(!choice.identifier_lines.is_empty());
    assert!(!choice.identifier_tokens.is_empty());
    for &(line, token) in &choice.identifier_tokens {
        assert!(matches!(
            detail.after_c[line].tokens[token].subject,
            Some(atlas_api::Subject::Local { .. })
        ));
    }
    let reason = detail
        .choices
        .iter()
        .find(|c| matches!(c.kind, atlas_api::ReviewChoiceKind::ReadingOpen { .. }))
        .unwrap();
    assert!(reason.before.is_none());
    assert_eq!(
        reason.after.as_deref(),
        Some("A caller is needed to explain this item.")
    );
    assert!(!reason.sources.is_empty());

    assert!(!choice.sources.is_empty());
    assert!(choice
        .identifier_lines
        .iter()
        .all(|&line| detail.after_c[line]
            .tokens
            .iter()
            .any(|t| t.text == "review_counter")));
    assert!(detail
        .open_items
        .iter()
        .any(|item| item.open == Some(true) && !item.sources.is_empty()));
    // The fake does not rebuild missing review material from its ordinary C or entry text.
    recording.review.as_mut().unwrap().function_details.clear();
    let fake = Fake::new(recording);
    assert!(fake
        .review_function_detail(fake.revision(), &row.id)
        .is_err());
}

#[test]
fn after_replays_the_unaligned_recorded_detail_with_missing_answer_control() {
    let mut recording = Fake::review().recording().clone();
    let review = recording
        .jobs
        .iter()
        .find_map(|(_, j)| j.as_ref().ok()?.review.clone())
        .unwrap();
    let id = review.functions.as_ref().unwrap()[0].id.clone();
    recording.review = Some(review);
    let fake = Fake::new(recording.clone());
    let after = fake.review_function_after(fake.revision(), &id).unwrap();
    assert!(after.c.is_empty() && after.c_rows.is_empty());
    let mut full = fake.review_function_detail(fake.revision(), &id).unwrap();
    assert!(!full.c_rows.is_empty());
    full.c.clear();
    full.c_rows.clear();
    full.notes
        .retain(|n| n != atlas_api::words::REVIEW_ALIGNMENT_FALLBACK);
    assert_eq!(after, full);
    recording.review.as_mut().unwrap().function_details.clear();
    let missing = Fake::new(recording);
    assert!(missing
        .review_function_after(missing.revision(), &id)
        .is_err());
}
