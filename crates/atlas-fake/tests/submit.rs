//! The fake replays gate answers and the ordinary atomic edit history, never a second gate.
use atlas_api::{Atlas, Command, Edit, Revision, SubmitRefusal};
use atlas_fake::Fake;

#[test]
fn recorded_acceptance_applies_one_batch_and_undo_restores_the_open_reading() {
    let mut fake = Fake::tiny();
    let (mut submission, _) = fake
        .recording()
        .submissions
        .iter()
        .find(|(_, a)| a.is_ok())
        .expect("an accepted submission is recorded")
        .clone();
    let before = fake.reading(fake.revision(), &submission.function).unwrap();
    let at = fake.revision();
    submission.against = at;
    fake.submit_function(submission.clone()).unwrap();
    assert_eq!(fake.revision(), Revision(at.0 + 1));
    assert_eq!(fake.history(fake.revision()).unwrap().undo.len(), 1);
    let after = fake.reading(fake.revision(), &submission.function).unwrap();
    assert_eq!(after.open(), before.open());
    assert!(after.may_submit());
    assert!(!before.may_submit());
    // Gate answers describe the pristine recording, so edited sessions need another answer.
    let mut again = submission.clone();
    again.against = fake.revision();
    let at = fake.revision();
    assert!(matches!(
        fake.submit_function(again),
        Err(SubmitRefusal::Request { .. })
    ));
    assert_eq!(fake.revision(), at);
    assert_eq!(fake.reading(at, &submission.function).unwrap(), after);
    fake.command(Command {
        against: fake.revision(),
        edit: Edit::Undo,
    })
    .unwrap();
    assert_eq!(
        fake.reading(fake.revision(), &submission.function).unwrap(),
        before
    );
    // Control: an absent answer cannot authorize the same otherwise recorded edit.
    let mut less = Fake::tiny().recording().clone();
    less.submissions
        .retain(|(s, _)| s.batch != submission.batch);
    let mut less = Fake::new(less);
    submission.against = less.revision();
    assert!(less.submit_function(submission).is_err());
    assert!(less.history(less.revision()).unwrap().undo.is_empty());
}

#[test]
fn recorded_incomplete_and_ready_refusals_are_structured_atomic_and_stale_checked() {
    let recording = Fake::tiny().recording().clone();
    let refusals: Vec<_> = recording
        .submissions
        .iter()
        .filter(|(_, a)| a.is_err())
        .cloned()
        .collect();
    assert!(refusals.len() >= 2);
    for (mut submission, answer) in refusals {
        let mut fake = Fake::new(recording.clone());
        let before = fake.reading(fake.revision(), &submission.function).unwrap();
        submission.against = fake.revision();
        assert_eq!(
            fake.submit_function(submission.clone()).map(|a| a.message),
            answer
        );
        assert!(matches!(answer, Err(SubmitRefusal::Items { items }) if !items.is_empty()));
        assert_eq!(
            fake.reading(fake.revision(), &submission.function).unwrap(),
            before
        );
        assert!(fake.history(fake.revision()).unwrap().undo.is_empty());
        // Control: remove the refusal answer; the fake reports missing recording instead.
        let mut less = recording.clone();
        less.submissions
            .retain(|(s, _)| s.batch != submission.batch);
        let mut less = Fake::new(less);
        submission.against = less.revision();
        assert!(matches!(
            less.submit_function(submission.clone()),
            Err(SubmitRefusal::Request { .. })
        ));
        submission.against = Revision(999);
        assert!(matches!(
            fake.submit_function(submission),
            Err(SubmitRefusal::Request {
                why: atlas_api::Refusal::Stale { .. }
            })
        ));
    }
}

#[test]
fn submission_previews_replay_without_changes_with_missing_answer_and_real_submit_controls() {
    let recording = Fake::tiny().recording().clone();
    assert_eq!(
        recording.submission_previews.len(),
        recording.submissions.len()
    );
    assert!(!recording.submission_previews.is_empty());
    for (submission, answer) in &recording.submission_previews {
        let mut fake = Fake::new(recording.clone());
        let at = fake.revision();
        let mut submission = submission.clone();
        submission.against = at;
        let before = fake.reading(at, &submission.function).unwrap();
        assert_eq!(fake.preview_submit_function(submission.clone()), *answer);
        assert_eq!(fake.revision(), at);
        assert!(fake.history(at).unwrap().undo.is_empty());
        assert_eq!(fake.reading(at, &submission.function).unwrap(), before);
        let preview = answer.as_ref().unwrap();
        let actual = fake.submit_function(submission.clone());
        assert_eq!(actual.as_ref().err(), preview.refusal.as_ref());
        if actual.is_ok() {
            assert_ne!(fake.revision(), at);
            assert_eq!(
                fake.reading(fake.revision(), &submission.function).unwrap(),
                preview.reading
            );
            let mut again = submission.clone();
            again.against = fake.revision();
            assert!(
                fake.preview_submit_function(again).is_err(),
                "recordings describe a fresh session only"
            );
        }
        let mut less = recording.clone();
        less.submission_previews.clear();
        assert!(Fake::new(less)
            .preview_submit_function(submission.clone())
            .is_err());
        let mut stale = submission.clone();
        stale.against = Revision(999);
        assert!(matches!(
            Fake::new(recording.clone()).preview_submit_function(stale),
            Err(SubmitRefusal::Request {
                why: atlas_api::Refusal::Stale { .. }
            })
        ));
    }
}
