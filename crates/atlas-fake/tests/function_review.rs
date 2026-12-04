// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use atlas_api::{Atlas, ReviewMark};
use atlas_fake::Fake;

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
