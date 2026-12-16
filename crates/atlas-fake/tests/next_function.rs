// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use atlas_api::{Atlas, Command};
use atlas_fake::Fake;

#[test]
fn run_cursor_replays_recorded_answers_with_missing_and_stale_controls() {
    let mut fake = Fake::tiny();
    let at = fake.revision();
    let ((libraries, attempted), expected) = fake.recording().next_function_runs[0].clone();
    let expected = expected.unwrap();
    assert_eq!(
        fake.next_function_after(at, &libraries, &attempted)
            .unwrap(),
        expected
    );
    assert!(expected
        .functions
        .iter()
        .all(|f| !attempted.contains(&f.id)));
    assert_ne!(
        fake.next_function(at, &libraries).unwrap(),
        expected,
        "control: forgetting the run cursor repeats the first pending function"
    );
    let mut removed = fake.recording().clone();
    removed.next_function_runs.clear();
    assert!(Fake::new(removed)
        .next_function_after(at, &libraries, &attempted)
        .is_err());
    let edit = fake
        .recording()
        .commands
        .iter()
        .find(|(_, result)| result.is_ok())
        .unwrap()
        .0
        .clone();
    fake.command(Command { against: at, edit }).unwrap();
    assert!(fake
        .next_function_after(at, &libraries, &attempted)
        .is_err());
    assert!(fake
        .next_function_after(fake.revision(), &libraries, &attempted)
        .is_err());
}

#[test]
fn queue_replays_app_answers_and_refuses_removed_or_stale_snapshots() {
    let mut fake = Fake::tiny();
    let scope = vec!["libSceTiny".into(), "libSceTinyCaller".into()];
    let at = fake.revision();
    let answer = fake.next_function(at, &scope).unwrap();
    assert!(!answer.functions.is_empty());
    assert_eq!(
        fake.next_function(at, &[scope[1].clone(), scope[0].clone(), scope[1].clone()])
            .unwrap(),
        answer
    );
    let mut less = fake.recording().clone();
    less.next_functions.clear();
    assert!(Fake::new(less).next_function(at, &scope).is_err());
    let edit = fake
        .recording()
        .commands
        .iter()
        .find(|(_, result)| result.is_ok())
        .unwrap()
        .0
        .clone();
    fake.command(Command { against: at, edit }).unwrap();
    assert!(fake.next_function(at, &scope).is_err());
    assert!(
        fake.next_function(fake.revision(), &scope).is_err(),
        "an edit needs a newly recorded queue, never stale work"
    );
}

#[test]
fn selected_targets_replay_in_order_with_removed_recording_and_edit_controls() {
    let mut fake = Fake::tiny();
    let at = fake.revision();
    let recorded = fake.recording().selected_function_runs.clone();
    assert!(
        recorded.len() >= 4,
        "sets, explicit identities and their cursors are recorded"
    );
    for ((selection, attempted), answer) in &recorded {
        assert_eq!(
            &fake.next_function_selected(at, selection, attempted),
            answer
        );
    }
    let ((selection, attempted), _) = &recorded[0];
    let mut removed = fake.recording().clone();
    removed.selected_function_runs.clear();
    assert!(Fake::new(removed)
        .next_function_selected(at, selection, attempted)
        .is_err());
    let edit = fake
        .recording()
        .commands
        .iter()
        .find(|(_, result)| result.is_ok())
        .unwrap()
        .0
        .clone();
    fake.command(Command { against: at, edit }).unwrap();
    assert!(fake
        .next_function_selected(at, selection, attempted)
        .is_err());
    assert!(fake
        .next_function_selected(fake.revision(), selection, attempted)
        .is_err());
}
